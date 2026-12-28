import AppKit
import SakaduBridge

/// 파일 작업 한 번의 결과 (Rust: sakadu::jobs::desk::Outcome)
nonisolated struct JobOutcome: Sendable {
    /// 알릴 말
    var note: String?
    /// 다시 읽은 뒤 고를 이름들
    var select: [String] = []
    /// 다시 읽은 뒤 이름 고치기를 시작할 이름 (새 폴더)
    var rename: String?
    /// 하지 못한 것이 있다: 알림을 닫을 때까지 남긴다
    var failed = false
    /// 되돌릴 수 있는 일(옮기기·복사·휴지통·복제·압축)을 기록했으면 그때의 기록 판: 알림에 되돌리기 단추를 붙인다
    var undoRev: UInt64?
}

/// 파일 작업 창구 (Rust: sakadu::jobs::desk). 덮어쓰지 않고, 지우기는 휴지통으로만 보낸다. 되돌리기 기록을 지닌다.
/// 작업은 뒷줄 하나에서 맡긴 차례대로 하나씩 하고, 끝나면 메인 줄에서 done을 부른다. 앱에 하나
nonisolated final class FileDesk: @unchecked Sendable {
    static let shared = FileDesk()

    private let raw: OpaquePointer
    private let queue = DispatchQueue(label: "sakadu.file-ops", qos: .userInitiated)
    /// 아직 끝나지 않은 작업 수와 되돌릴 것이 있는지 (메인 줄에서만 읽고 쓴다)
    @MainActor private(set) var busy = 0
    @MainActor private(set) var canUndo = false
    /// 되돌리기 기록의 판 (새 일을 기록하거나 되돌릴 때마다 는다. sakadu_desk_rev)
    @MainActor private(set) var rev: UInt64 = 0
    /// 다음에 되돌릴 일의 이름 (되돌리기 메뉴: "휴지통으로 이동 실행 취소")
    @MainActor private(set) var undoName: String?
    /// 다음에 다시 실행할 일의 이름 (되돌린 바로 뒤에만 있다. 없으면 다시 실행할 것이 없다)
    @MainActor private(set) var redoName: String?
    /// 지금 뒷줄에서 하고 있는 작업의 번호 (run이 돌려준 것). 하는 것이 없으면 nil
    @MainActor private(set) var running: Int?
    /// 맡은 일이 다 끝나면 부를 것들 (앱을 끌 때 기다린다)
    @MainActor private var idleWaiters: [@MainActor () -> Void] = []

    /// 맡은 일이 없으면 false. 있으면 다 끝났을 때(그 일의 뒷마무리까지 한 뒤) then을 부르기로 하고 true
    @MainActor func waitUntilIdle(_ then: @escaping @MainActor () -> Void) -> Bool {
        guard busy > 0 else { return false }
        idleWaiters.append(then)
        return true
    }
    @MainActor private var lastID = 0
    /// 이만큼 넘게 걸릴 때만 진행을 보인다 (시험은 0으로 둔다)
    @MainActor static var progressDelay: TimeInterval = 0.5

    private init() { raw = sakadu_desk_new() }

    /// 시험 모드 (앱의 --selftest만): 가짜 휴지통, 임시 폴더 밖은 멈춤
    static func testing() { sakadu_jobs_testing() }

    /// 여러 개를 하는 일(붙여넣기·끌어 놓기·복제)의 진행: (한 개수, 전체 개수). 하는 일이 없으면 nil.
    /// 뒷줄이 일하는 동안 메인 줄에서 읽는다
    func progress() -> (done: Int, total: Int)? {
        var done = 0, total = 0
        return sakadu_desk_progress(raw, &done, &total) ? (done, total) : nil
    }

    /// 지금 하는 일의 진행이 백분율인지 (압축하기·압축 풀기)
    func progressIsPercent() -> Bool { sakadu_desk_progress_percent(raw) }

    /// 지금 하는 일을 그만둔다: 하던 하나까지만 하고 남은 것은 하지 않는다 (압축은 바로 멈추고 만들던 것을 치운다)
    func cancel() { sakadu_desk_cancel(raw) }

    /// 맡긴 작업의 번호를 돌려준다 (running과 견준다). offersUndo: 그 일이 기록을 남기면 알림에 되돌리기 단추를 붙인다
    /// (옮기기·복사·휴지통·복제. Windows와 같다: 이름 바꾸기·새 폴더는 결과가 바로 보여 알리지 않는다)
    @MainActor @discardableResult
    private func run(offersUndo: Bool = false, _ work: @escaping @Sendable (OpaquePointer) -> OpaquePointer?, done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        busy += 1
        lastID += 1
        let id = lastID
        queue.async {
            let raw = self.raw
            DispatchQueue.main.async { MainActor.assumeIsolated { self.running = id } }
            let before = sakadu_desk_rev(raw)
            let o = work(raw)
            let rev = sakadu_desk_rev(raw)
            defer { sakadu_outcome_free(o) }
            var out = JobOutcome(note: sakadu_outcome_note(o).map { String(cString: $0) })
            out.select = (0..<sakadu_outcome_select_count(o)).compactMap { sakadu_outcome_select(o, $0).map { String(cString: $0) } }
            out.rename = sakadu_outcome_rename(o).map { String(cString: $0) }
            out.failed = sakadu_outcome_failed(o)
            let linksChanged = sakadu_outcome_links_changed(o)
            let can = sakadu_desk_can_undo(raw)
            if offersUndo, rev != before, can { out.undoRev = rev }
            let namePtr = sakadu_desk_undo_name(raw)
            let name = namePtr.map { String(cString: $0) }
            sakadu_string_free(namePtr)
            let redoPtr = sakadu_desk_redo_name(raw)
            let redo = redoPtr.map { String(cString: $0) }
            sakadu_string_free(redoPtr)
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    self.busy -= 1
                    if self.running == id { self.running = nil }
                    self.canUndo = can
                    self.rev = rev
                    self.undoName = name
                    self.redoName = redo
                    if linksChanged { NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil) }
                    done(out)
                    if self.busy == 0 {
                        let waiting = self.idleWaiters
                        self.idleWaiters = []
                        waiting.forEach { $0() }
                    }
                }
            }
        }
        return id
    }

    @MainActor func newFolder(in dir: String, done: @escaping @MainActor (JobOutcome) -> Void) {
        run({ sakadu_desk_new_folder($0, dir) }, done: done)
    }

    @MainActor func rename(in dir: String, from: String, to: String, fileID: UInt64, showHidden: Bool, done: @escaping @MainActor (JobOutcome) -> Void) {
        run({ sakadu_desk_rename($0, dir, from, to, fileID, showHidden) }, done: done)
    }

    @MainActor func trash(in dir: String, items: [(name: String, id: UInt64)], done: @escaping @MainActor (JobOutcome) -> Void) {
        let names = items.map(\.name), ids = items.map(\.id)
        run(offersUndo: true, { d in Self.withCStrings(names) { sakadu_desk_trash(d, dir, $0, ids, names.count) } }, done: done)
    }

    /// dir 안의 항목들을 숨기거나(hide) 숨김을 푼다 (#191). showHidden: 그 칸이 숨김 항목을 보이는지 (아니면 알림에 다시 보는 법)
    @MainActor @discardableResult
    func hide(in dir: String, items: [(name: String, id: UInt64)], hide: Bool, showHidden: Bool, done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        let names = items.map(\.name), ids = items.map(\.id)
        return run(offersUndo: true, { d in Self.withCStrings(names) { sakadu_desk_hide(d, dir, $0, ids, names.count, hide, showHidden) } }, done: done)
    }

    /// paths(전체 경로)를 dir로 복사하거나 (move면) 옮긴다. ids는 목록에서 본 번호 (모르면 0)
    @MainActor @discardableResult
    func paste(into dir: String, paths: [String], ids: [UInt64], move: Bool, done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        run(offersUndo: true, { d in Self.withCStrings(paths) { sakadu_desk_paste(d, dir, $0, ids, paths.count, move) } }, done: done)
    }

    /// 끌어다 놓아 옮기기: 같은 디스크의 것은 옮기고 다른 디스크의 것은 복사만 한다 (원본을 휴지통으로 보내지 않는다)
    @MainActor @discardableResult
    func drop(into dir: String, paths: [String], done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        let ids = paths.map { _ in UInt64(0) }
        return run(offersUndo: true, { d in Self.withCStrings(paths) { sakadu_desk_drop(d, dir, $0, ids, paths.count) } }, done: done)
    }

    /// Link 파일 paths를 묶인 폴더 dirs에서만 보이게 옮긴다 (#168. 모두면 Link 폴더 바로 아래로). here는 지금 보는 묶인 폴더
    @MainActor @discardableResult
    func linkScope(id: String, paths: [String], dirs: [String], here: String?, done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        run(offersUndo: true, { d in
            Self.withCStrings(paths) { p in Self.withCStrings(dirs) { sakadu_desk_link_scope(d, id, p, paths.count, $0, dirs.count, here) } }
        }, done: done)
    }

    /// dir 안의 항목들을 그 폴더에 복제한다 (번호를 붙인 이름으로)
    @MainActor @discardableResult
    func duplicate(in dir: String, items: [(name: String, id: UInt64)], done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        let names = items.map(\.name), ids = items.map(\.id)
        return run(offersUndo: true, { d in Self.withCStrings(names) { sakadu_desk_duplicate(d, dir, $0, ids, names.count) } }, done: done)
    }

    /// paths(전체 경로)를 zip 하나로 압축한다: 모두 한 폴더에 있으면 그 폴더에, 아니면 보고 있는 dir에
    @MainActor @discardableResult
    func zip(in dir: String, paths: [String], done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        run(offersUndo: true, { d in Self.withCStrings(paths) { sakadu_desk_zip(d, dir, $0, paths.count) } }, done: done)
    }

    /// 압축 파일들(전체 경로)을 저마다 있는 폴더에 푼다
    @MainActor @discardableResult
    func unzip(_ paths: [String], done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        run(offersUndo: true, { d in Self.withCStrings(paths) { sakadu_desk_unzip(d, $0, paths.count) } }, done: done)
    }

    @MainActor func undo(done: @escaping @MainActor (JobOutcome) -> Void) {
        run({ sakadu_desk_undo($0) }, done: done)
    }

    @MainActor @discardableResult
    func redo(done: @escaping @MainActor (JobOutcome) -> Void) -> Int {
        run({ sakadu_desk_redo($0) }, done: done)
    }

    private static func withCStrings<R>(_ list: [String], _ body: (UnsafePointer<UnsafePointer<CChar>?>?) -> R) -> R {
        let copies = list.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        var ptrs: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
        return ptrs.withUnsafeMutableBufferPointer { body(UnsafePointer($0.baseAddress)) }
    }

    /// 이름을 고칠 때 미리 골라 둘 앞부분 (파일은 확장자 앞까지)
    static func stemLength(_ name: String, isDir: Bool) -> Int { sakadu_stem_units(name, isDir) }
}

/// 파일 복사·붙여넣기에 쓰는 클립보드 (시험은 따로 둔 것을 써서 사용자의 클립보드를 건드리지 않는다)
enum FileClipboard {
    nonisolated(unsafe) static var board = NSPasteboard.general
    /// 서로 다른 폴더에서 함께 고른 것은 복사만 한다. 다른 곳에서 클립보드를 바꿨으면 적용하지 않는다
    private static var copyOnlyAt: Int?
    static var copyOnly: Bool { copyOnlyAt == board.changeCount }

    static func write(_ urls: [URL], copyOnly: Bool = false) {
        board.clearContents()
        board.writeObjects(urls as [NSURL])
        copyOnlyAt = copyOnly ? board.changeCount : nil
    }

    /// 글자를 담는다 (경로 복사)
    static func writeText(_ text: String) {
        board.clearContents()
        board.setString(text, forType: .string)
    }

    static func read() -> [String] {
        let urls = board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        return urls.map(\.path)
    }

    static var hasFiles: Bool {
        board.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true])
    }
}

/// 알림: 칸 아래쪽 가운데에 잠깐 떴다가 사라진다.
/// 하지 못했다는 알림(sticky)은 사라지지 않고, 누르거나 다음 알림이 올 때까지 남는다 (오른쪽에 × 표시)
final class ToastView: NSView {
    private let label = NSTextField(labelWithString: "")
    private let closeMark = NSImageView()
    /// 되돌리기 단추: 되돌릴 수 있는 일을 알릴 때만 (Windows와 같다)
    let undoButton = ToastButton("되돌리기")
    /// 알린 것을 이어서 고치는 단추 (Link에 넣은 뒤의 '범위 바꾸기'). 되돌리기 앞에 놓인다
    struct Action {
        let title: String
        /// 누른 단추를 받는다 (메뉴를 띄울 자리)
        let run: (NSView) -> Void
    }
    let actionButton = ToastButton("")
    private var action: Action?
    /// 글자·단추·× 자리 (알림마다 있는 것에 맞춰 바꾼다)
    private var trailing: [NSLayoutConstraint] = []
    private var timer: Timer?
    /// 닫을 때까지 남는 알림인지 (시험)
    private(set) var isSticky = false
    /// 지금 보이는 말 (시험)
    private(set) var text = ""

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.cornerRadius = Tok.rRow
        label.translatesAutoresizingMaskIntoConstraints = false
        label.lineBreakMode = .byTruncatingMiddle
        label.maximumNumberOfLines = 2
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        addSubview(label)
        closeMark.translatesAutoresizingMaskIntoConstraints = false
        closeMark.image = Icons.image("close", size: 12, label: "알림 닫기")
        closeMark.contentTintColor = NSColor.white.withAlphaComponent(0.7)
        closeMark.isHidden = true
        addSubview(closeMark)
        for b in [actionButton, undoButton] {
            b.translatesAutoresizingMaskIntoConstraints = false
            b.isHidden = true
            addSubview(b)
            NSLayoutConstraint.activate([
                b.centerYAnchor.constraint(equalTo: centerYAnchor),
                b.topAnchor.constraint(greaterThanOrEqualTo: topAnchor, constant: 4),
            ])
        }
        undoButton.onPress = { [weak self] in self?.pressUndo() }
        actionButton.onPress = { [weak self] in self?.pressAction() }
        placeTrailing(sticky: false)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Tok.spM),
            label.topAnchor.constraint(equalTo: topAnchor, constant: Tok.spXS + 2),
            label.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -(Tok.spXS + 2)),
            closeMark.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Tok.spM),
            closeMark.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        isHidden = true
        setAccessibilityRole(.staticText)
    }

    /// 진행을 보이는 중인지 (오래 걸리는 복사: "복사하는 중 3/12"). 이때 누르면 닫는 대신 그만둔다
    private(set) var isProgress = false
    private var onStop: (() -> Void)?

    /// 글자 뒤에 고치기 단추, 되돌리기 단추, 그 뒤에 × (있는 것만). 오른쪽 끝에서부터 놓는다
    private func placeTrailing(sticky: Bool) {
        NSLayoutConstraint.deactivate(trailing)
        trailing = []
        let buttons = [undoButton, actionButton].filter { !$0.isHidden }
        var end = sticky ? closeMark.leadingAnchor : trailingAnchor
        var gap: CGFloat = sticky ? -Tok.spS : buttons.isEmpty ? -Tok.spM : -6
        for b in buttons {
            trailing.append(b.trailingAnchor.constraint(equalTo: end, constant: gap))
            end = b.leadingAnchor
            gap = -Tok.spS
        }
        trailing.append(label.trailingAnchor.constraint(equalTo: end, constant: gap))
        NSLayoutConstraint.activate(trailing)
    }

    /// 메뉴는 단추 자리에 뜬다: 고르거나 닫은 뒤에 알림을 내린다 (그 사이 새 알림이 떴으면 그것은 둔다)
    private func pressAction() {
        guard let action else { return }
        let was = text
        timer?.invalidate()
        action.run(actionButton)
        if text == was { hide() }
    }

    /// 확인용: 고치기 단추의 글 (보일 때만)
    var debugAction: String? { isHidden || actionButton.isHidden ? nil : actionButton.title }

    private var onUndo: (() -> Void)?

    private func pressUndo() {
        let f = onUndo
        hide()
        f?()
    }

    /// 확인용: 되돌리기 단추가 보이는지 / 누른 것처럼
    var debugHasUndo: Bool { !isHidden && !undoButton.isHidden }
    func debugPressUndo() { undoButton.onPress?() }

    /// 누르면 닫는다 (남는 알림을 닫는 길). 진행 알림이면 그 일을 그만둔다
    private func press() {
        if isProgress { onStop?() } else { hide() }
    }

    override func mouseDown(with event: NSEvent) { press() }

    override func accessibilityPerformPress() -> Bool {
        press()
        return true
    }

    /// 진행 알림: 일이 끝날 때까지 남고, × 표시(누르면 stop)가 붙는다. 글자만 바뀔 때는 다시 읽어 주지 않는다
    func showProgress(_ note: String, stop: @escaping () -> Void) {
        let first = !isProgress
        onStop = stop
        if first {
            show(note, sticky: true)
            isProgress = true
            closeMark.image = Icons.image("close", size: 12, label: "그만두기")
            setAccessibilityHelp("누르면 그만둬요")
        } else if note != text {
            text = note
            label.attributedStringValue = NSAttributedString(string: note, attributes: TypeStyle.small.attrs(.white, align: .center, truncate: .byTruncatingMiddle))
            setAccessibilityLabel(note)
        }
    }

    /// 진행 알림을 내린다 (일이 끝났다. 결과 알림이 바로 이어진다)
    func endProgress() {
        guard isProgress else { return }
        hide()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func updateLayer() {
        layer?.backgroundColor = Pal.tip.resolved(in: effectiveAppearance).cgColor
    }

    /// undo가 있으면 되돌리기 단추를, action이 있으면 그 단추를 붙이고 조금 더 오래 둔다 (Windows와 같다: 7초)
    func show(_ note: String, sticky: Bool = false, undo: (() -> Void)? = nil, action: Action? = nil) {
        if isProgress {
            isProgress = false
            onStop = nil
            closeMark.image = Icons.image("close", size: 12, label: "알림 닫기")
            setAccessibilityHelp(nil)
        }
        text = note
        isSticky = sticky
        closeMark.isHidden = !sticky
        onUndo = undo
        undoButton.isHidden = undo == nil
        self.action = action
        actionButton.isHidden = action == nil
        actionButton.title = action?.title ?? ""
        placeTrailing(sticky: sticky)
        label.attributedStringValue = NSAttributedString(string: note, attributes: TypeStyle.small.attrs(.white, align: .center, truncate: .byTruncatingMiddle))
        setAccessibilityLabel(note)
        isHidden = false
        alphaValue = 1
        NSAccessibility.post(element: self, notification: .announcementRequested, userInfo: [.announcement: note])
        timer?.invalidate()
        timer = nil
        // 하지 못했다는 알림은 읽기 전에 사라지지 않게 남긴다
        if sticky { return }
        // 긴 말과 되돌리기 단추가 있는 알림은 조금 더 오래 둔다
        let time: TimeInterval = undo != nil || action != nil ? 7 : note.count > 40 ? 6 : 4
        timer = Timer.scheduledTimer(withTimeInterval: time, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.hide() }
        }
    }

    func hide() {
        timer?.invalidate()
        timer = nil
        isProgress = false
        onStop = nil
        onUndo = nil
        action = nil
        NSAnimationContext.runAnimationGroup({ $0.duration = 0.2; animator().alphaValue = 0 }, completionHandler: { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.alphaValue == 0 else { return }
                self.isHidden = true
                self.text = ""
            }
        })
    }
}

/// 알림 안의 단추 (되돌리기, 범위 바꾸기): 알림 바탕 위의 옅은 알약 (마우스를 올리면 조금 진하게. Windows와 같은 모양)
final class ToastButton: NSView {
    var onPress: (() -> Void)?
    private var hot = false { didSet { needsDisplay = true } }
    var title: String {
        didSet {
            setAccessibilityLabel(title)
            invalidateIntrinsicContentSize()
            needsDisplay = true
        }
    }

    init(_ title: String) {
        self.title = title
        super.init(frame: .zero)
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        setAccessibilityLabel(title)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    private var attrs: [NSAttributedString.Key: Any] { TypeStyle.small.attrs(.white) }

    override var intrinsicContentSize: NSSize {
        let w = (title as NSString).size(withAttributes: attrs).width
        return NSSize(width: ceil(w) + 24, height: 24)
    }

    override func draw(_ dirtyRect: NSRect) {
        let r = bounds
        NSColor.white.withAlphaComponent(hot ? 0.26 : 0.14).setFill()
        NSBezierPath(roundedRect: r, xRadius: r.height / 2, yRadius: r.height / 2).fill()
        let size = (title as NSString).size(withAttributes: attrs)
        (title as NSString).draw(at: NSPoint(x: r.midX - size.width / 2, y: r.midY - size.height / 2), withAttributes: attrs)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect], owner: self))
    }

    override func mouseEntered(with event: NSEvent) { hot = true }
    override func mouseExited(with event: NSEvent) { hot = false }
    override func mouseDown(with event: NSEvent) { onPress?() }
    override func isAccessibilityEnabled() -> Bool { true }

    override func accessibilityPerformPress() -> Bool {
        onPress?()
        return true
    }
}

/// 이름 고치기 칸: 항목 이름 자리에 겹쳐 띄운다. Return으로 정하고, Esc로 그만두고, 다른 곳을 누르면 정한다 (Finder와 같다)
final class RenameEditor: NSObject, NSTextFieldDelegate {
    let item: FileItem
    let dir: String
    let field = NSTextField()
    /// 정했으면 새 이름, 그만뒀으면 nil
    private let finish: (RenameEditor, String?) -> Void
    private var done = false
    private let style: TypeStyle
    private let center: Bool
    /// 칸이 넓어질 수 있는 끝 (목록: 줄 끝, 아이콘: 처음 너비 그대로)
    private let maxWidth: CGFloat

    init(item: FileItem, dir: String, frame: NSRect, style: TypeStyle, center: Bool, in host: NSView, finish: @escaping (RenameEditor, String?) -> Void) {
        self.item = item
        self.dir = dir
        self.finish = finish
        self.style = style
        self.center = center
        maxWidth = frame.width
        super.init()
        field.stringValue = item.name
        field.font = style.font
        field.alignment = center ? .center : .natural
        field.isBezeled = true
        field.bezelStyle = .squareBezel
        field.focusRingType = .exterior
        field.lineBreakMode = .byClipping
        field.cell?.isScrollable = true
        field.cell?.wraps = false
        field.delegate = self
        field.frame = frame
        field.setAccessibilityLabel("새 이름")
        host.addSubview(field)
        fit()
    }

    /// 목록에서는 칸을 글자 길이에 맞춘다 (치는 대로 늘어나고, 줄 끝을 넘지 않는다)
    private func fit() {
        guard !center else { return }
        let text = (field.stringValue as NSString).size(withAttributes: [.font: style.font]).width
        var f = field.frame
        f.size.width = min(maxWidth, max(80, ceil(text) + 24))
        field.frame = f
    }

    func controlTextDidChange(_ obj: Notification) { fit() }

    /// 칸을 띄우고 이름의 앞부분(확장자 앞)을 골라 둔다
    func begin() {
        field.window?.makeFirstResponder(field)
        let stem = FileDesk.stemLength(item.name, isDir: item.isDir)
        field.currentEditor()?.selectedRange = NSRange(location: 0, length: min(stem, (item.name as NSString).length))
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
        switch sel {
        case #selector(NSResponder.insertNewline(_:)):
            end(field.stringValue)
            return true
        case #selector(NSResponder.cancelOperation(_:)):
            end(nil)
            return true
        default:
            return false
        }
    }

    func controlTextDidEndEditing(_ obj: Notification) {
        end(field.stringValue)
    }

    func end(_ name: String?) {
        guard !done else { return }
        done = true
        field.delegate = nil
        field.removeFromSuperview()
        finish(self, name)
    }
}

/// 오래 걸리는 일의 진행 보기: 맡긴 일이 뒷줄에서 돌기 시작하고 조금 지나도 안 끝나면, 그 칸의 알림 자리에
/// "복사하는 중 3/12"를 띄우고 끝날 때까지 고쳐 쓴다. 금방 끝나는 일에는 아무것도 보이지 않는다
@MainActor final class ProgressWatch {
    /// 맡긴 작업의 번호 (맡긴 뒤에 적는다)
    var id = 0
    private let doing: String
    private weak var toast: ToastView?
    private var timer: Timer?
    private var since: Date?
    /// 진행 알림을 띄웠는지 (띄운 뒤에만 Esc로 그만둔다)
    private(set) var shown = false

    init(doing: String, toast: ToastView) {
        self.doing = doing
        self.toast = toast
        timer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.tick() }
        }
    }

    private func tick() {
        // 앞선 작업이 끝나 이 일이 돌기 시작한 때부터 잰다
        guard FileDesk.shared.running == id else { return }
        let start = since ?? Date()
        since = start
        guard Date().timeIntervalSince(start) >= FileDesk.progressDelay, let p = FileDesk.shared.progress() else { return }
        shown = true
        let count = FileDesk.shared.progressIsPercent() ? "\(doing)… \(p.done)%" : p.total > 1 ? "\(doing) \(p.done)/\(p.total)" : "\(doing)…"
        toast?.showProgress(count) { FileDesk.shared.cancel() }
    }

    func stop() {
        timer?.invalidate()
        timer = nil
        if shown { toast?.endProgress() }
        shown = false
    }
}

/// 맡겨서 아직 끝나지 않은 압축 파일 꺼내기 (모든 칸의 것). 꺼내기는 칸마다 뒷줄에서 따로 돌아, Esc는 모두를 그만두게 한다
@MainActor enum Extracting {
    static var running = 0

    /// 하나가 끝났다: 다 끝났으면 그만두라는 표시를 내린다 (다음 꺼내기는 그대로 한다)
    static func finished() {
        running = max(0, running - 1)
        if running == 0 { Archive.resetCancel() }
    }

    /// Esc: 꺼내는 중이면 모두 그만두게 한다. 꺼내는 것이 없으면 false
    static func cancel() -> Bool {
        guard running > 0 else { return false }
        Archive.cancel()
        return true
    }
}

/// 끌어 온 것에서 읽는 것
enum FileDrag {
    /// 맥이 고른 줄마다 따로 물어본다. 같은 끌기에서 같은 목록의 선택은 한 번만 검사한다
    private static weak var event: NSEvent?
    private static weak var listing: Listing?
    private static var rows = IndexSet()
    private static var accepted = false

    static func canStart(_ selected: IndexSet, in list: Listing, check: () -> Bool) -> Bool {
        if let current = NSApp.currentEvent, current === event, listing === list, rows == selected { return accepted }
        event = NSApp.currentEvent
        listing = list
        rows = selected
        accepted = check()
        return accepted
    }

    static func paths(_ info: NSDraggingInfo) -> [String] {
        let urls = info.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        return urls.map(\.path)
    }

    /// ⌥를 누르면 맥이 허락하는 동작을 복사 하나로 좁혀 준다
    static func copyOnly(_ info: NSDraggingInfo) -> Bool { info.draggingSourceOperationMask == .copy }
}

/// 폴더를 뜻하는 자리들(탭, 경로 조각)에 파일 놓기: 어느 자리 위에 있는지(hot)를 지니고, 판단과 실행은 칸에 맡긴다.
/// 그 자리를 그리는 뷰가 하나씩 지닌다 (hot이 바뀌면 다시 그린다)
@MainActor final class FolderDropZone {
    /// 놓으면 무엇을 할지 (경로들, ⌥로 복사만인지, 놓을 폴더). 놓을 수 없으면 빈 값
    var operation: (([String], Bool, String) -> NSDragOperation)?
    var perform: (([String], Bool, String) -> Bool)?
    /// 놓을 곳으로 강조할 자리 (놓을 수 있을 때만)
    private(set) var hot: Int? { didSet { if hot != oldValue { changed() } } }
    private let changed: () -> Void

    init(changed: @escaping () -> Void) { self.changed = changed }

    /// index 자리(그 폴더는 dest) 위로 끌고 왔다. 자리 밖이면 nil
    func over(paths: [String], copyOnly: Bool, index: Int?, dest: String?) -> NSDragOperation {
        let op = dest.flatMap { operation?(paths, copyOnly, $0) } ?? []
        hot = op.isEmpty ? nil : index
        return op
    }

    func leave() { hot = nil }

    func drop(paths: [String], copyOnly: Bool, dest: String?) -> Bool {
        hot = nil
        return dest.map { perform?(paths, copyOnly, $0) ?? false } ?? false
    }
}

// ── 칸의 파일 작업 ──

extension PaneViewController {
    /// 파일을 바꿀 수 있는 폴더를 보고 있다 (읽지 못한 폴더도, 압축 파일 안도 아니다)
    var canChangeFiles: Bool { tab.listing?.path == tab.path && tab.error == nil && !inArchive }

    /// 압축 파일 안을 보고 있다: 안은 읽기만 한다
    var inArchive: Bool { tab.listing?.archive != nil }

    /// 바꾸는 일을 할 수 없다: 압축 파일 안이면 읽기만 한다고 알리고, 다른 까닭이면 삑
    private func refuseChange() -> Bool {
        if inArchive {
            toast.show(Archive.readOnly)
            return true
        }
        if !canChangeFiles {
            NSSound.beep()
            return true
        }
        return false
    }

    /// 압축 파일 안의 항목들을 임시 폴더에 꺼낸 뒤 then(꺼낸 경로들). 꺼내는 동안 알리고, 못 꺼내면 까닭을 알린다.
    /// 꺼내는 동안 Esc로 그만둘 수 있다 (Extracting.cancel)
    func extractThen(_ archive: String, _ paths: [String], then: @escaping @MainActor ([String]) -> Void) {
        let note = Archive.extracting
        toast.show(note)
        Extracting.running += 1
        Task { [weak self] in
            let result = await Task.detached(priority: .userInitiated) { Archive.extract(archive, paths: paths) }.value
            Extracting.finished()
            switch result {
            case .success(let out):
                if let self, self.toast.text == note { self.toast.hide() }
                then(out)
            case .failure(let e) where e.message == Archive.cancelled:
                // 그만둔 것은 실패로 치지 않는다 (알림이 남지 않는다)
                self?.toast.show(e.message)
            case .failure(let e):
                self?.toast.show(e.message, sticky: true)
            }
        }
    }

    func newFolder() {
        if refuseChange() { return }
        endRename()
        let dir = tab.path
        FileDesk.shared.newFolder(in: dir) { [weak self] o in self?.apply(o, in: dir) }
    }

    /// 창구에는 한 폴더와 그 안의 이름들만 넘긴다. 펼친 폴더와 그 안의 항목을 함께 고른 경우도 여기서 막는다.
    private func selectedDirectory(_ items: [FileItem], warn: Bool = true) -> String? {
        guard let first = items.first else { return nil }
        if items.allSatisfy({ $0.depth == 0 }) { return tab.path }
        let dir = (first.path as NSString).deletingLastPathComponent
        guard items.dropFirst().allSatisfy({ ($0.path as NSString).deletingLastPathComponent.utf8.elementsEqual(dir.utf8) }) else {
            if warn { toast.show("같은 폴더 안의 항목만 함께 골라 주세요") }
            return nil
        }
        return dir
    }

    /// 이름 편집을 마치기 전에 보고 있는 폴더와 실제 작업할 폴더, 고른 항목과 파일 번호를 기억한다
    private func changeTargets() -> (root: String, dir: String, items: [(name: String, id: UInt64)])? {
        let items = selectedItems
        guard !items.isEmpty else { NSSound.beep(); return nil }
        guard !refuseChange(), let dir = selectedDirectory(items) else { return nil }
        let root = tab.path
        endRename()
        return (root, dir, items.map { ($0.name, $0.fileID) })
    }

    func trashSelection() {
        guard let (root, dir, items) = changeTargets() else { return }
        FileDesk.shared.trash(in: dir, items: items) { [weak self] o in self?.apply(o, in: root) }
    }

    /// 고른 것이 모두 숨김인가 (#191): true면 메뉴가 '숨김 풀기'. 고른 것이 없거나 바꿀 수 없는 곳(시작 화면·압축 파일 안)이면 nil.
    /// 디스크를 읽지 않고 목록에 적힌 것으로 정한다 (Windows와 같다: 메뉴를 열 때마다 부른다)
    var hideState: Bool? {
        let items = selectedItems
        guard !items.isEmpty, canChangeFiles, !inArchive else { return nil }
        return items.allSatisfy(\.isHidden)
    }

    var hideTitle: String { hideState == true ? "숨김 풀기" : "숨기기" }

    /// 고른 항목을 숨긴다. 모두 숨김이면 푼다 (일부만 숨겼으면 숨기기. Windows와 같다). 오래 걸리면 진행을 보인다
    func toggleHiddenSelection() {
        let picked = selectedItems
        // 커서 자리 항목으로 대신하지 않는다 (Windows와 같다)
        guard !picked.isEmpty else { toast.show("숨길 항목을 먼저 고르세요"); return }
        let hide = !picked.allSatisfy(\.isHidden)
        guard let (root, dir, items) = changeTargets() else { return }
        let show = showHidden
        watch(hide ? "숨기는 중" : "숨김 푸는 중") { FileDesk.shared.hide(in: dir, items: items, hide: hide, showHidden: show, done: $0) } then: { [weak self] o in
            self?.apply(o, in: root, parent: dir)
            if let self { self.delegate?.paneDidChangeAttributes(self, dir: dir) }
        }
    }

    /// 고른 것을 같은 폴더에 복제한다 (⌘D). 만든 것을 고른다
    func duplicateSelection() {
        guard let (root, dir, items) = changeTargets() else { return }
        watch("복제하는 중") { FileDesk.shared.duplicate(in: dir, items: items, done: $0) } then: { [weak self] o in self?.apply(o, in: root, parent: dir) }
    }

    /// 고른 것들을 같은 폴더의 zip 하나로 압축한다. 만든 것을 고른다
    func zipSelection() {
        guard let (root, dir, items) = changeTargets() else { return }
        let paths = items.map { (dir as NSString).appendingPathComponent($0.name) }
        watch("압축하는 중") { FileDesk.shared.zip(in: dir, paths: paths, done: $0) } then: { [weak self] o in self?.apply(o, in: root, parent: dir) }
    }

    /// 압축 풀기를 할 압축 파일들과 그것이 있는 폴더: 고른 것이 모두 압축 파일이면 그것들, 압축 파일 안에서는 보고 있는 그 압축 파일
    var unzipTargets: (paths: [String], dir: String)? {
        if let archive = tab.listing?.archive { return ([archive], (archive as NSString).deletingLastPathComponent) }
        let items = selectedItems
        guard canChangeFiles, !items.isEmpty, items.allSatisfy({ !$0.isDir && Archive.isName($0.name) }),
              let dir = selectedDirectory(items, warn: false) else { return nil }
        return (items.map(\.path), dir)
    }

    var unzipTitle: String { inArchive ? "이 압축 파일 풀기" : "압축 풀기" }

    /// 압축 파일들을 있는 폴더에 통째로 푼다. 푼 것을 고른다
    func unzipSelection() {
        guard let (paths, dir) = unzipTargets else { toast.show("압축 파일을 먼저 고르세요"); return }
        let (root, inside) = (tab.path, inArchive)
        endRename()
        watch("압축 푸는 중") { FileDesk.shared.unzip(paths, done: $0) } then: { [weak self] o in
            // 압축 파일 안을 보고 있었으면 푼 것은 그 밖에 있다: 알리기만 한다
            if inside { self?.notify(o) } else { self?.apply(o, in: root, parent: dir) }
        }
    }

    /// 여러 개를 하는 일을 맡기고, 오래 걸리면 진행을 보인다 (doing: "복사하는 중"). 끝나면 진행을 내리고 then
    func watch(_ doing: String, _ start: (@escaping @MainActor (JobOutcome) -> Void) -> Int, then: @escaping @MainActor (JobOutcome) -> Void) {
        let w = ProgressWatch(doing: doing, toast: toast)
        w.id = start { [weak self] o in
            w.stop()
            if let self, self.progressWatch === w { self.progressWatch = nil }
            then(o)
        }
        progressWatch?.stop()
        progressWatch = w
    }

    /// Esc: 진행을 보이고 있는 일을 그만둔다. 그런 일이 없으면 false
    func cancelFileOp() -> Bool {
        guard let w = progressWatch, w.shown else { return false }
        FileDesk.shared.cancel()
        return true
    }

    /// 고른 것을 클립보드에 담는다. 압축 파일 안이면 임시 폴더에 꺼낸 것을 담는다
    func copySelection() {
        let items = selectedItems
        guard !items.isEmpty else { NSSound.beep(); return }
        if let archive = tab.listing?.archive {
            extractThen(archive, items.map(\.path)) { FileClipboard.write($0.map { URL(fileURLWithPath: $0) }) }
            return
        }
        // 폴더를 복사하면 그 안의 항목도 따라간다. 함께 고른 자식은 따로 한 번 더 복사하지 않는다.
        let folders = Set(items.filter(\.expanded).map(\.path))
        let urls = items.compactMap { item -> URL? in
            var path = item.path
            for _ in 0..<item.depth {
                path = (path as NSString).deletingLastPathComponent
                if folders.contains(path) { return nil }
            }
            return item.url
        }
        FileClipboard.write(urls, copyOnly: selectedDirectory(items, warn: false) == nil)
    }

    /// 고른 것의 경로를 글자로 담는다 (한 줄에 하나, 따옴표 없이). 고른 것이 없으면 지금 폴더. 규칙과 말은 Windows와 같다
    func copyPaths() {
        guard !tab.isStart else { NSSound.beep(); return }
        var paths = selectedItems.map(\.path)
        if paths.isEmpty { paths = [tab.path] }
        FileClipboard.writeText(paths.joined(separator: "\n"))
        toast.show(paths.count == 1 ? "경로를 복사했어요: \(paths[0])" : "경로 \(paths.count)개를 복사했어요")
    }

    /// 지금 탭(또는 그 탭)의 폴더 경로를 글자로 담는다 (경로 줄의 경로 복사 단추, 탭 메뉴. 말은 Windows와 같다)
    func copyFolderPath(of t: PaneTab? = nil) {
        let path = (t ?? tab).path
        guard path.hasPrefix("/") else { NSSound.beep(); return }
        FileClipboard.writeText(path)
        toast.show("경로를 복사했어요: \(path)")
    }

    /// 클립보드의 파일을 이 폴더로 복사하거나 (move면) 옮긴다
    func pasteFiles(move: Bool) {
        if refuseChange() { return }
        if move && FileClipboard.copyOnly {
            toast.show("서로 다른 폴더의 항목은 복사만 할 수 있어요. 옮기려면 한 폴더씩 골라 주세요")
            return
        }
        endRename()
        let paths = FileClipboard.read()
        // 아래 Link 구역에서 고른 채면 그 구역의 폴더로 (#168)
        if linkShelf.paste(then: { pane, dest, note in pane.paste(paths, into: dest, move: move, note: note) }) { return }
        let dir = tab.path
        watch(move ? "옮기는 중" : "복사하는 중") { FileDesk.shared.paste(into: dir, paths: paths, ids: paths.map { _ in 0 }, move: move, done: $0) } then: { [weak self] o in self?.apply(o, in: dir, into: dir) }
    }

    /// 보고 있는 폴더가 아닌 곳(Link 구역의 폴더)에 붙여 넣는다
    private func paste(_ paths: [String], into dest: String, move: Bool, note: String?) {
        watch(move ? "옮기는 중" : "복사하는 중") { FileDesk.shared.paste(into: dest, paths: paths, ids: paths.map { _ in 0 }, move: move, done: $0) } then: { [weak self] o in self?.placed(o, in: dest, note: note) }
    }

    func undoFileOp() {
        endRename()
        let dir = tab.path
        FileDesk.shared.undo { [weak self] o in self?.applyHistory(o, in: dir) }
    }

    /// 작업 결과 알림: 되돌릴 수 있는 일이면 되돌리기 단추를 붙인다 (Windows와 같다).
    /// into: 파일을 넣은 폴더. Link 폴더면 묶인 폴더 모두에서 보인다고 알리고 '범위 바꾸기' 단추를 붙인다 (#168)
    func notify(_ o: JobOutcome, into dest: String? = nil) {
        guard let note = o.note else { return }
        let offer = dest.flatMap { scopeOffer(o, into: $0) }
        toast.show(offer?.note ?? note, sticky: o.failed, undo: o.undoRev.map { rev in { [weak self] in self?.undoFromToast(rev) } }, action: offer?.action)
    }

    /// 알림의 되돌리기: 알린 뒤로 다른 일·되돌리기가 없었을 때만 되돌린다 (그 일이 기록 맨 위에 있다. Windows와 같다).
    /// 다른 일이 아직 도는 중이어도 하지 않는다 (그 일이 끝난 뒤에 되돌리면 그 일을 되돌린다)
    func undoFromToast(_ rev: UInt64) {
        let desk = FileDesk.shared
        // 고치는 중이면 undoFileOp의 endRename이 새 작업을 맡겨 엉뚱한 일을 되돌릴 수 있다
        guard renaming == nil, desk.rev == rev, desk.busy == 0, desk.canUndo else { return }
        undoFileOp()
    }

    func redoFileOp() {
        endRename()
        let dir = tab.path
        watch("다시 하는 중") { FileDesk.shared.redo(done: $0) } then: { [weak self] o in self?.applyHistory(o, in: dir) }
    }

    /// 되돌리기·다시 실행 결과에는 이름만 온다. 펼친 폴더가 있으면 같은 이름의 다른 줄을 고르지 않도록 원래 선택을 따른다
    private func applyHistory(_ outcome: JobOutcome, in dir: String) {
        var o = outcome
        if !tab.expanded.isEmpty { o.select = [] }
        apply(o, in: dir)
    }

    /// 작업 결과대로 알리고, 그 폴더를 아직 보고 있으면 다시 읽어 고른다
    func apply(_ o: JobOutcome, in dir: String, parent: String? = nil, into: String? = nil) {
        notify(o, into: into)
        guard tab.path == dir else { return }
        if !o.select.isEmpty {
            if let parent, parent != dir {
                tab.selection = o.select.map { (parent as NSString).appendingPathComponent($0) }
            } else {
                tab.selection = o.select
            }
        }
        // 새로 만든 것이 걸러 보기에 걸려 안 보이면 이름 칸을 열 수 없다: 먼저 푼다 (Windows와 같다)
        if o.rename != nil { clearFilter() }
        pendingRename = o.rename.map { (tab, dir, $0) }
        if o.select.isEmpty && o.rename == nil { rememberSelection() }
        loadCurrent()
    }

    // ── 이름 고치기 ──

    /// 고른 항목 하나의 이름 고치기를 시작한다 (Return)
    func renameSelection() {
        let rows = selectedRows
        guard rows.count == 1, let l = tab.listing, rows[0] < l.count else { NSSound.beep(); return }
        if refuseChange() { return }
        beginRename(row: rows[0])
    }

    /// 이름이 name인 항목의 이름 고치기를 시작한다 (다시 읽은 뒤: 새 폴더)
    func beginRename(named name: String) {
        guard let l = tab.listing, let row = l.index(of: name) else { return }
        beginRename(row: row)
    }

    private func beginRename(row: Int) {
        guard let l = tab.listing, row < l.count else { return }
        endRename()
        let item = l[row]
        let host: NSView, frame: NSRect, style: TypeStyle, center: Bool
        if tab.stop.isIcons {
            let path = grid.indexPath(row: row)
            grid.selectionIndexPaths = [path]
            takeSelection()
            grid.scrollToItems(at: [path], scrollPosition: .nearestHorizontalEdge)
            grid.layoutSubtreeIfNeeded()
            guard let cell = grid.item(at: path) as? IconItem else { return }
            let r = cell.view.convert(cell.nameFrame, to: grid)
            let w = max(r.width, min(cell.view.frame.width + Tok.spL, 220))
            let inGrid = NSRect(x: r.midX - w / 2, y: r.minY, width: w, height: TypeStyle.small.line + 6)
            // 따라오는 고정한 아이콘이면 격자 밖(스크롤 뷰)에 띄운다: 스크롤해도 아이콘과 함께 제자리에 있다
            let banded = grid.isFrozen(row: row)
            host = banded ? gridHost : grid
            frame = banded ? grid.convert(inGrid, to: gridHost) : inGrid
            style = .small
            center = true
        } else {
            table.selectRowIndexes([row], byExtendingSelection: false)
            table.scrollRowToVisible(row)
            guard let col = table.tableColumns.firstIndex(where: { $0.identifier.rawValue == "name" }),
                  let cell = table.view(atColumn: col, row: row, makeIfNecessary: true) as? FileCell,
                  let label = cell.textField else { return }
            let r = label.convert(label.bounds, to: table)
            let cellR = cell.convert(cell.bounds, to: table)
            let inTable = NSRect(x: r.minX - 3, y: cellR.midY - (TypeStyle.body.line + 4) / 2, width: cellR.maxX - r.minX - Tok.spXS, height: TypeStyle.body.line + 4)
            // 따라오는 고정한 줄이면 띠에 띄운다 (목록의 그 줄은 띠 밑에 가려 있을 수 있다. 고치는 동안 띠는 늘 보인다)
            let banded = row < table.frozenRows
            host = banded ? pinBand : table
            frame = banded ? pinBand.fromTable(inTable) : inTable
            style = .body
            center = false
        }
        let dir = tab.path
        let editor = RenameEditor(item: item, dir: dir, frame: frame, style: style, center: center, in: host) { [weak self] ed, name in
            self?.renameEnded(ed, name)
        }
        renaming = editor
        // 띠에 띄웠으면 띠가 먼저 보여야 칸이 키보드를 받는다
        placePinBand()
        editor.begin()
        // 이름을 고치는 동안 미리 보기 카드를 숨긴다
        delegate?.paneDidSelect(self)
    }

    /// 이름 고치기 칸이 있으면 지금 글자로 정한다
    func endRename() {
        renaming?.end(renaming?.field.stringValue)
    }

    private func renameEnded(_ ed: RenameEditor, _ name: String?) {
        if renaming === ed { renaming = nil }
        placePinBand()
        delegate?.paneDidSelect(self)
        // 칸에 키보드를 돌려준다 (다른 곳을 눌러 끝났으면 그대로 둔다)
        if view.window?.firstResponder == nil || view.window?.firstResponder === view.window { focus() }
        let deferred = reloadAfterRename
        reloadAfterRename = false
        guard let name, name != ed.item.name else {
            if deferred { reload() }
            return
        }
        let rename = { [weak self] in
            guard let self else { return }
            let parent = ed.item.depth == 0 ? ed.dir : (ed.item.path as NSString).deletingLastPathComponent
            FileDesk.shared.rename(in: parent, from: ed.item.name, to: name, fileID: ed.item.fileID, showHidden: self.showHidden) { [weak self] o in
                self?.apply(o, in: ed.dir, parent: parent)
            }
        }
        // 파일의 확장자를 바꾸거나 지우면 한 번 묻는다 (Windows와 같다). 아니요면 친 이름 그대로 이름 칸을 다시 연다.
        // 이름 칸이 닫히는 도중이라 한 박자 뒤에 묻는다
        let ext = { (s: String) in (s as NSString).pathExtension.lowercased() }
        guard !ed.item.isDir, !inArchive, ext(ed.item.name) != ext(name) else { return rename() }
        DispatchQueue.main.async { [weak self] in
            if Self.confirmExtension(ed.item.name, name) { return rename() }
            guard let self, self.tab.path == ed.dir, self.renaming == nil else { return }
            self.beginRename(named: ed.item.selectionKey)
            self.renaming?.field.stringValue = name
            if deferred { self.reloadAfterRename = true }
        }
    }

    /// 확장자를 바꿀지 묻는다 (바꾸기 전 이름, 친 이름). 시험은 바꿔 끼운다
    static var confirmExtension: (String, String) -> Bool = { old, new in
        let a = NSAlert()
        a.alertStyle = .warning
        a.messageText = "확장자를 바꿀까요?"
        a.informativeText = "확장자를 바꾸면 파일을 열지 못할 수도 있어요.\n‘\(old)’ → ‘\(new)’"
        a.addButton(withTitle: "바꾸기")
        a.addButton(withTitle: "취소")
        return a.runModal() == .alertFirstButtonReturn
    }

    // ── 끌어 놓기 ──

    /// 끌기 시작할 때 실을 것: 그 줄의 파일 (압축 파일 안의 항목은 디스크에 없어 끌 수 없다)
    func dragItem(row: Int) -> NSPasteboardWriting? {
        guard let l = tab.listing, row >= 0, row < l.count, canChangeFiles else { return nil }
        // 다른 앱에 놓으면 그쪽에서 원본을 옮길 수도 있다. 여러 폴더에 걸친 선택은 끌기 전에 막는다.
        if !l.opened.isEmpty, table.numberOfSelectedRows > 1, table.isRowSelected(row) {
            guard FileDrag.canStart(table.selectedRowIndexes, in: l, check: { selectedDirectory(selectedItems) != nil }) else { return nil }
        }
        return NSURL(fileURLWithPath: l[row].path)
    }

    /// 놓을 폴더: 폴더 줄 위에 놓으면 그 폴더, 그 밖에는 지금 폴더. 놓을 수 없으면 nil (읽지 못한 폴더, 압축 파일 안)
    func dropFolder(onRow row: Int?) -> String? {
        guard let l = tab.listing, canChangeFiles else { return nil }
        if let row, row < l.count, l[row].isFolder { return l[row].path }
        return tab.path
    }

    /// 끌어 온 파일들을 dest에 놓으면 할 일. 맥의 관례대로: 같은 디스크면 옮기고 다른 디스크면 복사한다. ⌥를 누르면 늘 복사.
    /// 할 것이 없으면 nil: 제자리에 옮기기, 폴더를 자기 자신이나 자기 안으로 넣기
    static func dropPlan(paths: [String], to dest: String, copyOnly: Bool) -> (paths: [String], move: Bool)? {
        guard !paths.isEmpty else { return nil }
        // 폴더를 자기 자신이나 자기 안에 넣을 수는 없다
        if paths.contains(where: { dest == $0 || dest.hasPrefix($0 + "/") }) { return nil }
        func volume(_ p: String) -> NSObject? {
            (try? URL(fileURLWithPath: p).resourceValues(forKeys: [.volumeIdentifierKey]))?.volumeIdentifier as? NSObject
        }
        if copyOnly { return (paths, false) }
        let sameDisk = volume(paths[0]).map { $0.isEqual(volume(dest)) } ?? false
        let move = sameDisk
        if move {
            // 이미 그 폴더에 있는 것은 옮길 것이 없다
            let rest = paths.filter { ($0 as NSString).deletingLastPathComponent != dest }
            return rest.isEmpty ? nil : (rest, true)
        }
        return (paths, false)
    }

    /// 끌고 있는 것을 dest에 놓으면 무엇을 할지 (맥이 커서 모양으로 보인다). 놓을 수 없으면 빈 값
    func dropOperation(_ info: NSDraggingInfo, to dest: String) -> NSDragOperation {
        dropOperation(paths: FileDrag.paths(info), copyOnly: FileDrag.copyOnly(info), to: dest)
    }

    func dropOperation(paths: [String], copyOnly: Bool, to dest: String) -> NSDragOperation {
        guard let plan = Self.dropPlan(paths: paths, to: dest, copyOnly: copyOnly) else { return [] }
        return plan.move ? .move : .copy
    }

    /// 놓았다: 창구에 맡긴다 (덮어쓰지 않고 번호를 붙이고, ⌘Z로 되돌릴 수 있다. 붙여넣기와 같은 길)
    func performDrop(_ info: NSDraggingInfo, to dest: String) -> Bool {
        performDrop(paths: FileDrag.paths(info), copyOnly: FileDrag.copyOnly(info), to: dest)
    }

    /// note: 다 넣었으면 대신 알릴 말 (Link 폴더에서 연결된 폴더 하나에 놓았을 때: 어디에 들어갔는지)
    func performDrop(paths: [String], copyOnly: Bool, to dest: String, note: String? = nil) -> Bool {
        guard let plan = Self.dropPlan(paths: paths, to: dest, copyOnly: copyOnly) else { return false }
        drop(paths: plan.paths, to: dest, move: plan.move, note: note)
        return true
    }

    /// 탭·경로 조각처럼 폴더를 뜻하는 자리에 놓기: 디스크의 폴더일 때만 (압축 파일과 그 안은 읽기만 한다)
    func wireDrops(_ zone: FolderDropZone) {
        zone.operation = { [weak self] paths, copyOnly, dest in
            // 시작 화면 탭은 폴더가 아니라 놓을 곳이 없다
            guard let self, dest.hasPrefix("/"), Archive.of(dest) == nil else { return [] }
            return self.dropOperation(paths: paths, copyOnly: copyOnly, to: dest)
        }
        zone.perform = { [weak self] paths, copyOnly, dest in
            guard let self, dest.hasPrefix("/"), Archive.of(dest) == nil else { return false }
            return self.performDrop(paths: paths, copyOnly: copyOnly, to: dest)
        }
    }

    func drop(paths: [String], to dest: String, move: Bool, note: String? = nil) {
        endRename()
        // 옮기기는 끌어다 놓기의 길로: 여러 디스크의 것을 함께 끌어 왔으면 다른 디스크의 것은 복사만 한다 (원본을 휴지통으로 보내지 않는다)
        watch(move ? "옮기는 중" : "복사하는 중") {
            move ? FileDesk.shared.drop(into: dest, paths: paths, done: $0) : FileDesk.shared.paste(into: dest, paths: paths, ids: paths.map { _ in 0 }, move: false, done: $0)
        } then: { [weak self] o in self?.placed(o, in: dest, note: note) }
    }

    /// 폴더 dest에 넣는 일이 끝났다. note: 다 넣었으면 대신 알릴 말
    private func placed(_ outcome: JobOutcome, in dest: String, note: String?) {
        var o = outcome
        if let note, !o.failed, o.undoRev != nil { o.note = note }
        // 폴더 줄 위에 놓았으면 보고 있는 폴더는 그대로다: 알리기만 하고 다시 읽는다
        if dest == tab.path {
            apply(o, in: dest, into: dest)
        } else {
            notify(o, into: dest)
            reload()
        }
    }

    // ── 우클릭 메뉴 ──

    /// 누른 줄의 메뉴. 고르지 않은 줄을 누르면 그 줄만 고르고, 고른 것 가운데 하나를 누르면 고른 것 모두에 한다 (Finder와 같다).
    /// 빈 곳을 누르면 선택을 풀고 폴더의 메뉴를 보인다. 휴지통은 실수로 누르지 않게 맨 끝에 둔다
    func contextMenu(row: Int?) -> NSMenu? {
        guard let l = tab.listing, tab.error == nil else { return nil }
        if let row, row < l.count {
            if !selectedRows.contains(row) { select(rows: [row]) }
        } else {
            select(rows: [])
        }
        let n = selectedItems.count
        let menu = NSMenu()
        menu.autoenablesItems = false
        func add(_ title: String, _ action: Selector, on: Bool = true) {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            item.isEnabled = on
            menu.addItem(item)
        }
        // 고정하기·고정 풀기 (지금 작업 공간에)와 즐겨찾기에 추가 (어느 공간에서나). 메인 창이 받는다: 고른 것, 빈 곳이면 지금 폴더
        func addPin() {
            guard let main = view.window?.windowController as? MainWindowController else { return }
            let item = NSMenuItem(title: main.pinTitle, action: #selector(MainWindowController.togglePin(_:)), keyEquivalent: "")
            item.target = main
            menu.addItem(item)
            let fav = NSMenuItem(title: "Global에 추가", action: #selector(MainWindowController.addFavorite(_:)), keyEquivalent: "")
            fav.target = main
            menu.addItem(fav)
        }
        // 압축 파일 안에서는 눌러 볼 수 있게 두고, 누르면 읽기만 한다고 알린다 (메뉴 막대와 같다)
        let canChange = canChangeFiles || inArchive
        if n > 0 {
            add("열기", #selector(menuOpen(_:)))
            // 확장자별 줄 (#179, Windows와 같다): 열기 바로 아래. 고른 것이 모두 파일이고 그 종류마다 같은 앱을 두었을 때만.
            // 압축 파일 안과 앱 묶음(.app 따위, Windows의 실행 파일)에는 두지 않는다
            if !inArchive, selectedItems.allSatisfy({ !$0.isDir }) {
                let files = selectedItems.map(\.path)
                for app in MenuApps.forFiles(files) {
                    let item = NSMenuItem(title: app.label, action: #selector(menuOpenMenuApp(_:)), keyEquivalent: "")
                    item.target = self
                    item.representedObject = MenuAppPick(app: app, files: files)
                    menu.addItem(item)
                }
            }
            if !tabbableSelection.isEmpty { add("새 탭에서 열기", #selector(menuOpenTabs(_:))) }
            // 다른 앱으로 열기: 파일만 골랐을 때 (압축 파일 안의 것은 꺼내야 해서 뺀다)
            if !inArchive, selectedItems.allSatisfy({ !$0.isFolder }) {
                let item = NSMenuItem(title: "다른 앱으로 열기", action: nil, keyEquivalent: "")
                item.submenu = openWithMenu(selectedItems.map { URL(fileURLWithPath: $0.path) })
                menu.addItem(item)
            }
            add("훑어보기", #selector(menuQuickLook(_:)))
            menu.addItem(.separator())
            add("이름 바꾸기", #selector(menuRename(_:)), on: canChange && n == 1)
            add("복사하기", #selector(copy(_:)))
            add("경로 복사", #selector(menuCopyPaths(_:)))
            add("복제", #selector(duplicate(_:)), on: canChange)
            menu.addItem(.separator())
            if !inArchive, unzipTargets != nil { add(unzipTitle, #selector(menuUnzip(_:))) }
            add("압축하기", #selector(menuZip(_:)), on: canChange)
            menu.addItem(.separator())
            // 맨 위에 고정: 이 폴더의 목록에서 (폴더에 붙는다). 아래의 고정하기는 사이드바의 고정한 곳이다
            if topState != nil { add(topTitle, #selector(menuTop(_:))) }
            // 숨기기·숨김 풀기 (#191): Windows처럼 맨 위에 고정 바로 아래
            if hideState != nil { add(hideTitle, #selector(menuHide(_:))) }
            addPin()
            addLinkMenu(to: menu)
            // Link 폴더(나 그 안의 범위 폴더)를 직접 열었다: 고른 파일을 함께 볼 폴더 (#168)
            if canChangeFiles, let scope = scopeItem(paths: selectedItems.map(\.path), here: nil) { menu.addItem(scope) }
            menu.addItem(.separator())
            add("휴지통으로 이동", #selector(menuTrash(_:)), on: canChange)
        } else {
            add("새 폴더", #selector(menuNewFolder(_:)), on: canChange)
            add("붙여넣기", #selector(paste(_:)), on: canChange && FileClipboard.hasFiles)
            add("여기로 옮기기", #selector(pasteMove(_:)), on: canChange && FileClipboard.hasFiles)
            add("경로 복사", #selector(menuCopyPaths(_:)))
            if inArchive { add(unzipTitle, #selector(menuUnzip(_:))) }
            menu.addItem(.separator())
            // 정렬 기준: 메뉴 막대의 보기 › 정렬 기준과 같은 줄 (메인 창이 받는다)
            if let main = view.window?.windowController as? MainWindowController {
                menu.addItem(withTitle: "정렬 기준", action: nil, keyEquivalent: "").submenu = MainWindowController.sortMenu(target: main)
                menu.addItem(withTitle: "분류 방법", action: nil, keyEquivalent: "").submenu = MainWindowController.groupMenu(target: main)
            }
            menu.addItem(.separator())
            addPin()
            // Link: 고른 것이 없으면 이 칸의 폴더가 대상 (Windows와 같다)
            addLinkMenu(to: menu)
            add("다시 읽기", #selector(menuReload(_:)))
        }
        return menu
    }

    /// 다른 앱으로 열기의 줄: 기본 앱이 맨 위, 그 아래 열 수 있는 앱들(이름 차례), 맨 끝에 직접 고르기
    private func openWithMenu(_ files: [URL]) -> NSMenu {
        let menu = NSMenu()
        let (main, others) = OpenWith.apps(files)
        func add(_ app: URL) {
            let item = NSMenuItem(title: OpenWith.name(app), action: #selector(menuOpenWith(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = OpenWith.Pick(files: files, app: app)
            let icon = NSWorkspace.shared.icon(forFile: app.path)
            icon.size = NSSize(width: 16, height: 16)
            item.image = icon
            menu.addItem(item)
        }
        if let main {
            add(main)
            menu.addItem(.separator())
        }
        others.forEach(add)
        if !others.isEmpty { menu.addItem(.separator()) }
        let other = NSMenuItem(title: "기타…", action: #selector(menuOpenWith(_:)), keyEquivalent: "")
        other.target = self
        other.representedObject = OpenWith.Pick(files: files, app: nil)
        menu.addItem(other)
        // '.확장자' 첫 메뉴에 두기 (#179, Windows와 같다): 파일 하나일 때, 같은 앱들에 둔 것은 체크. 겹친 앱(같은 찾을 이름·보일 이름)은 한 번
        let apps = (main.map { [$0] } ?? []) + others
        if files.count == 1, let ext = MenuApps.ext(of: files[0].path), !apps.isEmpty, files.allSatisfy({ !Self.isAppBundle($0) }) {
            let placed = MenuApps.all().filter { $0.ext == ext }
            let pins = NSMenu()
            var seen: [(String, String)] = []
            for app in apps {
                let (name, id) = (OpenWith.name(app), OpenWith.id(app))
                guard !seen.contains(where: { $0.0.lowercased() == id.lowercased() && $0.1 == name }) else { continue }
                seen.append((id, name))
                let item = NSMenuItem(title: name, action: #selector(menuPinApp(_:)), keyEquivalent: "")
                item.target = self
                item.representedObject = MenuAppPick(app: MenuApps.App(ext: ext, name: name, id: id), files: [])
                item.state = placed.contains { $0.id.lowercased() == id.lowercased() && $0.name == name } ? .on : .off
                pins.addItem(item)
            }
            menu.addItem(.separator())
            menu.addItem(withTitle: "‘.\(ext)’ 첫 메뉴에 두기", action: nil, keyEquivalent: "").submenu = pins
        }
        return menu
    }

    /// 앱 묶음(.app 따위)인가: 확장자별 줄을 두지 않는다 (Windows가 실행 파일 종류에 두지 않는 것과 같다)
    private static func isAppBundle(_ url: URL) -> Bool { Kinds.isPackageExt(url.pathExtension.lowercased()) }

    /// 확장자별 줄과 첫 메뉴에 두기의 줄이 들고 가는 것
    final class MenuAppPick: NSObject {
        let app: MenuApps.App
        let files: [String]
        init(app: MenuApps.App, files: [String]) {
            self.app = app
            self.files = files
        }
    }

    /// 첫 메뉴에 두기 (#179): 두었으면 빼고, 아니면 둔다. 바로 저장하고 알린다 (Windows와 같은 말)
    @objc private func menuPinApp(_ sender: NSMenuItem) {
        guard let pick = sender.representedObject as? MenuAppPick else { return }
        let app = pick.app
        switch MenuApps.toggle(ext: app.ext, name: app.name, id: app.id) {
        case .on: toast.show("첫 메뉴에 ‘\(app.label)’를 두었어요")
        case .off: toast.show("첫 메뉴에서 ‘\(app.label)’를 뺐어요")
        case .refused(let why): toast.show(why)
        }
    }

    /// 확장자별 줄 (#179): 고른 파일 모두를 그 앱으로. 많으면 열기처럼 먼저 묻는다.
    /// 앱은 그 파일들을 열 수 있는 앱 목록에서 다시 찾는다: 없으면(지웠거나 연결이 바뀌었다) 열지 않고 알린다
    @objc private func menuOpenMenuApp(_ sender: NSMenuItem) {
        guard let pick = sender.representedObject as? MenuAppPick else { return }
        if pick.files.count > Self.openAskOver, !Self.confirmOpenMany(pick.files.count) { return }
        let files = pick.files.map { URL(fileURLWithPath: $0) }
        guard let app = OpenWith.find(id: pick.app.id, name: pick.app.name, files: files) else {
            toast.show("‘\(pick.app.name)’ 앱을 찾지 못했어요 · 설정에서 뺄 수 있어요")
            return
        }
        OpenWith.open(files, app)
    }

    @objc private func menuOpenWith(_ sender: NSMenuItem) {
        guard let pick = sender.representedObject as? OpenWith.Pick else { return }
        guard let app = pick.app ?? OpenWith.choose() else { return }
        if pick.files.count > Self.openAskOver, !Self.confirmOpenMany(pick.files.count) { return }
        OpenWith.open(pick.files, app)
    }

    @objc private func menuOpen(_ sender: Any?) { openSelection() }
    @objc private func menuOpenTabs(_ sender: Any?) { openSelectionInTabs() }
    @objc private func menuQuickLook(_ sender: Any?) { toggleQuickLook() }
    @objc private func menuRename(_ sender: Any?) { renameSelection() }
    @objc private func menuTrash(_ sender: Any?) { trashSelection() }
    @objc private func menuNewFolder(_ sender: Any?) { newFolder() }
    @objc private func menuReload(_ sender: Any?) { reload() }
    @objc private func menuTop(_ sender: Any?) { toggleTop() }
    @objc private func menuHide(_ sender: Any?) { toggleHiddenSelection() }
    @objc private func menuCopyPaths(_ sender: Any?) { copyPaths() }
    @objc private func menuZip(_ sender: Any?) { zipSelection() }
    @objc private func menuUnzip(_ sender: Any?) { unzipSelection() }

    // ── 메뉴 ──

    @objc func undo(_ sender: Any?) { undoFileOp() }
    @objc func redo(_ sender: Any?) { redoFileOp() }
    @objc func copy(_ sender: Any?) { copySelection() }
    @objc func duplicate(_ sender: Any?) { duplicateSelection() }
    @objc func paste(_ sender: Any?) { pasteFiles(move: false) }
    @objc func pasteMove(_ sender: Any?) { pasteFiles(move: true) }

    func validateFileMenu(_ item: NSMenuItem) -> Bool? {
        switch item.action {
        case #selector(undo(_:)):
            // 무엇을 되돌리는지 메뉴에 보인다 (맥의 관례: "휴지통으로 이동 실행 취소")
            item.title = FileDesk.shared.undoName.map { "\($0) 실행 취소" } ?? "실행 취소"
            return FileDesk.shared.canUndo
        case #selector(redo(_:)):
            // 맥의 관례: "휴지통으로 이동 실행 복귀"
            item.title = FileDesk.shared.redoName.map { "\($0) 실행 복귀" } ?? "실행 복귀"
            return FileDesk.shared.redoName != nil
        case #selector(copy(_:)): return !selectedItems.isEmpty
        // 압축 파일 안에서는 눌러 볼 수 있게 두고, 누르면 읽기만 한다고 알린다
        case #selector(duplicate(_:)): return (canChangeFiles || inArchive) && !selectedItems.isEmpty
        // 압축 파일 안에서는 눌러 볼 수 있게 두고, 누르면 읽기만 한다고 알린다
        case #selector(paste(_:)), #selector(pasteMove(_:)): return (canChangeFiles || inArchive) && FileClipboard.hasFiles
        default: return nil
        }
    }
}

extension PaneViewController: NSMenuItemValidation {
    func validateMenuItem(_ item: NSMenuItem) -> Bool { validateFileMenu(item) ?? true }
}

/// 다른 앱으로 열기: 어떤 앱이 열 수 있는지는 맥에 묻는다. 시험은 길을 바꿔 끼운다
/// 파일·앱을 맥의 '열기'로 연다. 기다리지 않는다: 잠든 외장 디스크의 파일이면 맥이 종류를 읽는 동안 창이 멈췄다
/// (Windows #189와 같은 뜻). 열지 못해도 전처럼 따로 알리지 않는다
enum Launch {
    static func open(_ url: URL) {
        NSWorkspace.shared.open(url, configuration: NSWorkspace.OpenConfiguration(), completionHandler: nil)
    }
}

enum OpenWith {
    final class Pick: NSObject {
        let files: [URL]
        /// nil이면 직접 고른다 (기타…)
        let app: URL?
        init(files: [URL], app: URL?) {
            self.files = files
            self.app = app
        }
    }

    /// 고른 파일을 모두 열 수 있는 앱들: 첫 파일의 기본 앱과 나머지 (이름 차례)
    static var apps: ([URL]) -> (main: URL?, others: [URL]) = { files in
        guard let first = files.first else { return (nil, []) }
        var all = Set(NSWorkspace.shared.urlsForApplications(toOpen: first).map(\.standardizedFileURL))
        for f in files.dropFirst() { all.formIntersection(NSWorkspace.shared.urlsForApplications(toOpen: f).map(\.standardizedFileURL)) }
        var main = NSWorkspace.shared.urlForApplication(toOpen: first)?.standardizedFileURL
        if let m = main, !all.contains(m) { main = nil }
        let others = all.filter { $0 != main }.sorted { name($0).localizedStandardCompare(name($1)) == .orderedAscending }
        return (main, others)
    }

    static var open: ([URL], URL) -> Void = { files, app in
        NSWorkspace.shared.open(files, withApplicationAt: app, configuration: NSWorkspace.OpenConfiguration())
    }

    /// 기타…: 응용 프로그램 폴더에서 앱을 고르게 한다
    static var choose: () -> URL? = {
        let panel = NSOpenPanel()
        panel.directoryURL = URL(fileURLWithPath: "/Applications")
        panel.allowedContentTypes = [.application]
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.prompt = "열기"
        return panel.runModal() == .OK ? panel.url : nil
    }

    /// 확장자별 줄(#179)에 적을 찾을 이름: 번들 id (없으면 앱의 경로)
    static func id(_ app: URL) -> String { Bundle(url: app)?.bundleIdentifier ?? app.path }

    /// 확장자별 줄의 앱을 다시 찾는다: 고른 파일을 모두 열 수 있는 앱 가운데 찾을 이름(대소문자는 가리지 않는다)과 보일 이름이 같은 것,
    /// 없으면 찾을 이름만 같은 첫 것 (앱을 고치며 이름이 바뀌었을 수 있다. Windows와 같다). 없으면 nil
    static func find(id: String, name: String, files: [URL]) -> URL? {
        let (main, others) = apps(files)
        let same = ((main.map { [$0] } ?? []) + others).filter { self.id($0).lowercased() == id.lowercased() }
        return same.first { self.name($0) == name } ?? same.first
    }

    static func name(_ app: URL) -> String {
        let shown = FileManager.default.displayName(atPath: app.path)
        return shown.hasSuffix(".app") ? String(shown.dropLast(4)) : shown
    }
}
