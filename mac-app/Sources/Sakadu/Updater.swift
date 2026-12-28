import AppKit
import SwiftUI

/// 새 버전 알림 (Windows의 src/app/update_ui.rs와 같다): 켜고 나서 잠시 뒤와 10분마다, 앱에 돌아왔을 때 GitHub에 물어, 새 버전이 있으면 작업 막대에 칩을 띄운다.
/// 누르면 받아서 바꿔 넣고 새 버전으로 다시 켠다 (화면은 세션에서 돌아온다). ×를 누르면 하루 동안 알리지 않는다
final class Updater: ObservableObject {
    static let shared = Updater()

    /// 확인하고 알리기를 켜 두었는지
    @Published private(set) var check = UpdateRule.check
    /// 받을 수 있는 새 버전 ('나중에'를 눌러 칩이 없어도 설정에서는 보인다)
    @Published private(set) var offer: UpdateWork.Offer?
    /// 칩에 보이는 단계
    @Published private(set) var stage: UpdateStage?
    /// 마지막으로 알린 말 (설정에 보인다)
    @Published private(set) var note: String?
    /// 설정에서 직접 누른 '지금 확인'이 어떻게 됐는지
    @Published private(set) var byHand = UpdateByHand.idle
    /// 단계가 바뀌었다 (작업 막대의 칩)
    var onStage: (UpdateStage?) -> Void = { _ in }
    /// 알릴 말이 생겼다 (지금 칸의 알림)
    var onNote: (String) -> Void = { _ in }
    private var timer: Timer?
    /// 마지막으로 물은 때 (맥이 잠든 동안도 센다)
    private var asked: ContinuousClock.Instant?
    private var away: (any NSObjectProtocol)?

    /// 자체 시험·그림 찍기와 개발용 빌드는 묻지 않는다 (개발용 빌드는 시험용 서버를 줄 때만)
    private static let enabled: Bool = {
        let args = CommandLine.arguments
        guard !args.contains("--selftest"), !args.contains("--snapshot"), UpdateWork.here.pathExtension == "app" else { return false }
        #if DEBUG
        return UpdateRule.times.test
        #else
        return true
        #endif
    }()

    /// 처음 확인을 예약한다 (앱을 켤 때 한 번)
    func start() {
        guard Self.enabled else { return }
        after(TimeInterval(UpdateRule.times.first_secs)) { $0.look() }
        away = NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.back() }
        }
    }

    /// 앱에 돌아왔다: 마지막으로 물은 지 잠시 지났으면 바로 묻는다 (처음 묻는 것은 start가 예약해 두었다)
    private func back() {
        guard stage == nil, let asked, asked.duration(to: .now) >= .seconds(UpdateRule.times.back_secs) else { return }
        look()
    }

    private func after(_ seconds: TimeInterval, _ then: @escaping @MainActor (Updater) -> Void) {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: seconds, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { if let self { then(self) } }
        }
    }

    private func look() {
        after(TimeInterval(UpdateRule.times.every_secs)) { $0.look() }
        // 꺼 두었거나, 이미 알리고 있거나 받는 중이면 묻지 않는다
        if check, stage == nil { ask(byHand: false) }
        if Self.pressForTest == "ask" { lookNow() }
    }

    /// 시험: 알림이나 '지금 확인'을 스스로 누른다 (시험용 서버를 쓸 때만)
    private static let pressForTest = UpdateRule.times.test ? ProcessInfo.processInfo.environment[UpdateWork.pressForTest] : nil

    private func ask(byHand hand: Bool) {
        asked = .now
        Task {
            let answer = await Task.detached(priority: hand ? .userInitiated : .utility) { await UpdateWork.look() }.value
            if answered(answer, byHand: hand), Self.pressForTest != nil { press() }
        }
    }

    /// 물은 답을 받았다. 새 버전을 보이게 됐으면 true
    @discardableResult
    private func answered(_ answer: UpdateWork.Answer, byHand hand: Bool) -> Bool {
        if hand {
            let state: UpdateByHand = switch answer {
            case .found: .idle
            case .latest: .latest
            case .unknown: .unknown
            }
            show(byHand: state)
        }
        // 묻는 동안 끄거나 누른 것은 그대로 둔다. 직접 누른 확인은 알리기를 꺼 두었어도 받는다 (칩 없이 설정에만 보인다)
        guard case .found(let found) = answer, check || hand, stage == nil else { return false }
        offer = found
        let tell = found.version.mayTell
        if tell { set(.ready(found.version)) }
        return tell || hand
    }

    /// 설정의 '지금 확인': 알리기를 꺼 두었어도 한 번 묻고, 결과를 그 줄에 보인다
    func lookNow() {
        guard byHand != .asking else { return }
        note = nil
        // 개발용 빌드와 자체 시험은 눌러도 묻지 않는다
        guard Self.enabled else { return show(byHand: .unknown) }
        show(byHand: .asking)
        ask(byHand: true)
    }

    private func show(byHand h: UpdateByHand) {
        h.log()
        byHand = h
    }

    /// 설정 창을 새로 열었다: 예전에 확인한 결과는 잊는다
    func forgetByHand() {
        if byHand != .asking { byHand = .idle }
    }

    /// 지금 끄면 하던 일을 잃는지: 파일 작업이나 압축 파일에서 꺼내기가 남아 있다
    private var isBusy: Bool { FileDesk.shared.busy > 0 || Extracting.running > 0 }

    /// 칩이나 설정의 '업데이트'를 눌렀다
    func press() {
        if let stage, !stage.isIdle { return }
        guard stage != .failed, let offer else {
            set(nil)
            return openReleases()
        }
        note = nil
        if let t = UpdateWork.blocked { return trouble(t) }
        if isBusy { return trouble(.busy) }
        set(.getting(0))
        Task {
            let got = await Task.detached(priority: .userInitiated) {
                await UpdateWork.fetch(offer) { p in Task { @MainActor in Updater.shared.got(p) } }
            }.value
            switch got {
            case .failure(let t): trouble(t)
            case .success(let staged):
                // 받는 동안 시작한 파일 작업이 있으면 바꾸지 않고 다시 누르게 한다
                if isBusy {
                    UpdateWork.discard(staged.folder)
                    return trouble(.busy)
                }
                set(.installing)
                let bad = await Task.detached(priority: .userInitiated) { UpdateWork.swap(staged) }.value
                if let bad { trouble(bad) } else { restart() }
            }
        }
    }

    private func got(_ percent: UInt8) {
        if case .getting = stage { set(.getting(percent)) }
    }

    /// 새 버전으로 다시 켠다. 바꾸는 사이에 시작한 파일 작업이나 열린 확인 창이 있으면 끝날 때까지 1초마다 다시 본다
    private func restart() {
        if isBusy || NSApp.modalWindow != nil || NSApp.windows.contains(where: { $0.attachedSheet != nil }) {
            return after(1) { $0.restart() }
        }
        if UpdateWork.openAfterQuit() { return NSApp.terminate(nil) }
        offer = nil
        set(nil)
        say(UpdateRule.restartYourself)
    }

    private func trouble(_ t: UpdateTrouble) {
        switch t {
        // 실패가 아니다: 알림을 그대로 두어 다시 누를 수 있게 한다
        case .busy, .moved: set(offer.map { .ready($0.version) })
        // 이 맥에서는 직접 받아도 열 수 없다: 하루 동안 알리지 않는다
        case .oldSystem:
            offer?.version.putOff()
            offer = nil
            set(nil)
        case .network, .broken, .noWrite: set(.failed)
        }
        say(t.text)
    }

    private func say(_ text: String) {
        note = text
        onNote(text)
    }

    private func set(_ s: UpdateStage?) {
        guard stage != s else { return }
        s?.log()
        stage = s
        onStage(s)
    }

    /// 칩의 ×: 새 버전 알림은 하루 미루고, 실패 알림은 지운다
    func later() {
        if case .ready(let v) = stage { v.putOff() }
        set(nil)
    }

    /// 설정의 켜고 끄기. 켜면 바로 확인한다
    func setCheck(_ on: Bool) {
        guard UpdateRule.setCheck(on) else {
            note = "설정을 저장하지 못했어요."
            return
        }
        check = on
        note = nil
        if on {
            if Self.enabled, stage == nil { look() }
        } else if stage?.isIdle != false {
            set(nil)
            offer = nil
        }
    }

    /// 직접 받는 곳
    func openReleases() {
        if let url = URL(string: UpdateRule.latestURL) { NSWorkspace.shared.open(url) }
    }

    /// 확인용: 묻지 않고 그 답을 받은 것처럼 (자체 시험, 그림 찍기)
    func debugAnswer(_ a: UpdateWork.Answer, byHand: Bool) { answered(a, byHand: byHand) }

    /// 확인용: 묻지 않고 그 단계로 (자체 시험, 그림 찍기)
    func debugShow(_ s: UpdateStage?, offer o: UpdateWork.Offer? = nil) {
        offer = o
        set(s)
    }
}

/// 작업 막대의 새 버전 칩: 칸 나누기 단추 바로 왼쪽의 비어 있던 자리 (자리는 공용 계산 ui::toolbar::update_chip).
/// 옅은 강조 색 바탕에 강조 색 글자, 하지 못했을 때는 단추 묶음의 무채색 판
final class UpdateChip: NSView {
    let press = UpdateChipPart(), close = UpdateChipPart()
    private(set) var stage: UpdateStage?

    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        addSubview(press)
        addSubview(close)
        isHidden = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func show(_ s: UpdateStage?) {
        stage = s
        let ink = s == .failed ? Pal.text : Pal.chipText
        let ready = if case .ready = s { true } else { false }
        press.set(icon: nil, ink: ink, name: s?.text ?? "", tip: s?.tip, on: s?.isIdle == true)
        close.set(icon: "close", ink: ink, name: ready ? UpdateRule.laterTip : "닫기", tip: ready ? UpdateRule.laterTip : "닫기", on: s?.isIdle == true)
        needsDisplay = true
        superview?.needsLayout = true
    }

    /// 막대가 단추를 놓은 뒤에 부른다 (left: 쓸 수 있는 왼쪽 끝, layout: 칸 나누기 단추의 자리)
    func place(left: CGFloat, layout: CGRect) {
        let spot = stage.flatMap { s in
            layout.width > 0 ? Geom.updateChip(left: left, layout: layout, full: UpdateChipPart.width(s.text), short: UpdateChipPart.width(s.short), closable: s.isIdle) : nil
        }
        isHidden = spot == nil
        guard let spot, let stage else { return }
        frame = spot.chip
        let (dx, dy) = (-spot.chip.minX, -spot.chip.minY)
        press.frame = NSRect(x: 0, y: 0, width: spot.chip.width - spot.close.width, height: spot.chip.height)
        press.label = (spot.isShort ? stage.short : stage.text, spot.text.offsetBy(dx: dx, dy: dy))
        close.isHidden = spot.close.width <= 0
        close.frame = spot.close.offsetBy(dx: dx, dy: dy)
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        let strong = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        (stage == .failed ? (strong ? Pal.window : Pal.control) : Pal.accentSoft).setFill()
        NSBezierPath(roundedRect: bounds, xRadius: Tok.toolR, yRadius: Tok.toolR).fill()
        guard strong else { return }
        Pal.sepStrong.setStroke()
        NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: Tok.toolR, yRadius: Tok.toolR).stroke()
    }
}

/// 칩 안에서 누르는 곳 하나 (글자 또는 ×)
final class UpdateChipPart: NSView {
    var onPress: (() -> Void)?
    /// 글자와 그 자리 (이 뷰의 좌표)
    var label: (text: String, at: NSRect) = ("", .zero) { didSet { needsDisplay = true } }
    private var icon: String?
    private var ink = NSColor.labelColor
    private var tip: String?
    private(set) var isOn = false
    private var hot = false { didSet { needsDisplay = true } }

    override var isFlipped: Bool { true }

    static func width(_ text: String) -> CGFloat { (text as NSString).size(withAttributes: TypeStyle.body.attrs(.labelColor)).width }

    /// name: 손쉬운 사용이 읽는 이름, on: 누를 수 있는지
    func set(icon: String?, ink: NSColor, name: String, tip: String?, on: Bool) {
        (self.icon, self.ink, self.tip, isOn) = (icon, ink, tip, on)
        if !on { hot = false; Tip.shared.cancel(for: self) }
        setAccessibilityElement(true)
        setAccessibilityRole(on ? .button : .staticText)
        setAccessibilityLabel(name)
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        if hot {
            Pal.hover.setFill()
            NSBezierPath(roundedRect: bounds.insetBy(dx: 3, dy: 3), xRadius: Tok.toolR - 3, yRadius: Tok.toolR - 3).fill()
        }
        if let icon {
            let r = NSRect(x: bounds.midX - 6, y: bounds.midY - 6, width: 12, height: 12)
            Icons.image(icon, size: 12, color: ink)?.draw(in: r, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        } else {
            let attrs = TypeStyle.body.attrs(ink)
            let h = (label.text as NSString).size(withAttributes: attrs).height
            // 폭은 이미 글자에 맞췄다: 반올림 때문에 끝이 …로 바뀌지 않게 조금 넉넉히 준다
            (label.text as NSString).draw(in: NSRect(x: label.at.minX, y: (label.at.midY - h / 2).rounded(), width: label.at.width + 2, height: h), withAttributes: attrs)
        }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    override func mouseEntered(with event: NSEvent) {
        hot = isOn
        if let tip { Tip.shared.schedule(for: self, name: tip, key: nil) }
    }

    override func mouseExited(with event: NSEvent) {
        hot = false
        Tip.shared.cancel(for: self)
    }

    // 누를 수 없는 동안에도 받는다 (막대의 창 끌기로 넘어가지 않게)
    override func mouseDown(with event: NSEvent) { Tip.shared.cancel(for: self) }

    override func mouseUp(with event: NSEvent) {
        if isOn, bounds.contains(convert(event.locationInWindow, from: nil)) { onPress?() }
    }

    override func accessibilityPerformPress() -> Bool {
        guard isOn else { return false }
        onPress?()
        return true
    }
}

/// 설정 › 일반의 새 버전 구역 (Windows 설정 › 정보의 새 버전 줄과 같은 말)
struct UpdateSection: View {
    @ObservedObject var updater: Updater

    var body: some View {
        Section {
            Toggle("새 버전 알리기", isOn: Binding(get: { updater.check }, set: { updater.setCheck($0) }))
            LabeledContent {
                if updater.stage?.isIdle == false {
                    ProgressView().controlSize(.small)
                } else if updater.offer != nil && updater.stage != .failed {
                    Button("업데이트") { updater.press() }
                } else {
                    HStack(spacing: 8) {
                        Button("릴리스 열기") { updater.openReleases() }
                        if updater.stage != .failed {
                            Button("지금 확인") { updater.lookNow() }.disabled(updater.byHand == .asking)
                        }
                    }
                }
            } label: {
                Text(title)
                Text(detail)
            }
        } header: {
            Text("새 버전")
        } footer: {
            VStack(alignment: .leading, spacing: 4) {
                Text(updater.check ? "창을 볼 때와 10분마다 GitHub에 새 버전을 확인해요. 파일 이름이나 검색어는 보내지 않아요."
                     : "꺼 두어도 ‘지금 확인’으로 직접 확인하고 업데이트할 수 있어요.")
                if let note = updater.note { Text(note).foregroundStyle(.red) }
            }
        }
    }

    private var title: String {
        guard let offer = updater.offer, updater.stage != .failed else { return "새 버전" }
        return "새 버전 \(offer.version.text)"
    }

    private var detail: String {
        if let stage = updater.stage, !stage.isIdle { return stage.text }
        if updater.stage == .failed { return "업데이트하지 못했어요 · 릴리스 페이지에서 직접 받을 수 있어요" }
        return updater.offer == nil ? updater.byHand.text : "받아서 바꾸고 다시 켜요 · 화면은 그대로 돌아와요"
    }
}
