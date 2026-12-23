import AppKit

/// 창 위 작업 막대 (Windows와 같다): 칸 카드들 위의 높이 52 줄. 오른쪽 끝부터 찾기, 새 폴더·숨김 항목 묶음, 칸 나누기 단추.
/// 자리는 공용 계산 그대로다 (ui::toolbar::toolbar_geom): 좁으면 숨김 항목 → 새 폴더 → 돋보기 차례로 빠진다 (모두 메뉴와 단축키로 된다).
/// 뒤로·앞으로는 칸마다 경로 줄에 있고, 폴더 이름은 탭과 경로에 있어 여기에 두지 않는다. 로고도 두지 않는다 (사용자 결정).
/// 신호등 단추는 맥의 것 그대로다: 비워 둔 시스템 도구 막대가 이 줄 높이의 가운데에 둔다. 빈 곳을 끌면 창이 움직인다
final class Workbar: NSView {
    /// 칸 나누기: 지금 모양 그림과 아래 꺾쇠. 누르면 메뉴
    let layoutButton = IconButton(icon: "more", tip: "화면 나누기", key: "⌥⌘1~5", size: NSSize(width: 52, height: Tok.ctrl), radius: Tok.toolR)
    let newFolderButton = IconButton(icon: "folder-add", tip: "새 폴더", key: "⇧⌘N", size: NSSize(width: Tok.toolW, height: Tok.ctrl), radius: Tok.toolR)
    /// 숨김 파일 보기 (눈: 감으면 숨김, 뜨면 보임). 켜져 있으면 옅은 강조 색 바탕
    let hiddenButton = IconButton(icon: "eye-off", tip: "숨김 파일 보기", key: "⇧⌘.", size: NSSize(width: Tok.toolW, height: Tok.ctrl), radius: Tok.toolR)
    /// 찾기 (돋보기에서 그 자리로 펼쳐지는 입력 칸). 창이 넣어 준다
    var search: SearchBox? {
        didSet {
            oldValue?.removeFromSuperview()
            guard let s = search else { return }
            s.translatesAutoresizingMaskIntoConstraints = true
            s.onResize = { [weak self] in
                self?.needsLayout = true
                self?.layoutSubtreeIfNeeded()
            }
            addSubview(s)
            needsLayout = true
        }
    }
    /// 왼쪽 끝 (칸 카드의 왼쪽 가장자리. 사이드바가 내용 위에 떠 있으면 그만큼 비운다)
    var left: CGFloat = Tok.margin { didSet { if left != oldValue { needsLayout = true } } }
    /// 사이드바를 접었을 때 신호등 오른쪽에 남는 지금 공간 단추 (목록·회전판 보기. Windows drop_compact_rect)
    let compact = WorkspaceCompact()
    var showsCompact = false {
        didSet {
            guard showsCompact != oldValue else { return }
            compact.isHidden = !showsCompact
            needsLayout = true
        }
    }
    /// 새 버전 알림 (칸 나누기 단추 왼쪽의 빈 자리. 알릴 것이 없으면 숨어 있다)
    let updateChip = UpdateChip()
    /// 칸 나누기 메뉴가 열려 있다 (단추를 옅은 강조 색으로)
    var layoutOpen = false { didSet { layoutButton.isOn = layoutOpen; needsDisplay = true } }

    private var geom = Geom.Toolbar(layout: .zero, tools: .zero, newFolder: .zero, hidden: .zero, search: .zero)

    override var isFlipped: Bool { true }
    /// 창 옮기기는 mouseDown이 직접 한다 (맥에 맡기면 두 번 누르기가 막대까지 오는지 알 수 없다)
    override var mouseDownCanMoveWindow: Bool { false }

    override init(frame: NSRect) {
        super.init(frame: frame)
        for b in [layoutButton, newFolderButton, hiddenButton] {
            b.translatesAutoresizingMaskIntoConstraints = true
            b.inset = 3
            addSubview(b)
        }
        hiddenButton.onRing = true
        compact.isHidden = true
        addSubview(compact)
        addSubview(updateChip)
        setAccessibilityElement(true)
        setAccessibilityRole(.toolbar)
        setAccessibilityLabel("작업 막대")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// 칸 나누기 그림 (지금 모양. 단추 안 왼쪽 8~32 자리: Windows paint_toolbar와 같다. 아래 꺾쇠는 막대가 옅게 그린다)
    func setLayout(_ layout: PaneLayout) {
        let w: CGFloat = 52
        let art = NSImage(size: NSSize(width: w, height: 16), flipped: false) { _ in
            Icons.layout(layout.saved).draw(in: NSRect(x: 8 + 2, y: 0, width: 20, height: 16))
            return true
        }
        art.isTemplate = true
        layoutButton.setArt(art)
        layoutButton.setAccessibilityValue(layout.name)
    }

    /// 숨김 항목 단추: 켜져 있으면 뜬 눈에 옅은 강조 색 바탕
    func setHidden(_ on: Bool) {
        hiddenButton.isOn = on
        if let art = Icons.image(on ? "eye" : "eye-off", label: hiddenButton.tipName) { hiddenButton.setArt(art) }
        hiddenButton.setAccessibilityValue(on ? 1 : 0)
    }

    override func layout() {
        super.layout()
        let open = search?.expanded == true
        // 지금 공간 단추: 신호등 오른쪽, 막대 높이의 가운데 (도구 막대는 그 오른쪽부터. Windows drop_toolbar_left)
        var from = left
        if showsCompact {
            let side = Tok.wsCompact
            let x = max(left, lightsRight + Tok.spS)
            compact.frame = NSRect(x: x, y: ((Tok.bar - side) / 2).rounded(), width: side, height: side)
            from = compact.frame.maxX + Tok.spS
        }
        geom = Geom.toolbar(left: from, right: bounds.width - Tok.margin, newFolder: true, hidden: true, search: search != nil,
                            searchW: open ? SearchBox.openWidth : 0)
        let place: [(NSView, CGRect)] = [(layoutButton, geom.layout), (newFolderButton, geom.newFolder), (hiddenButton, geom.hidden)]
        for (v, r) in place {
            v.isHidden = r.width <= 0
            if r.width > 0 { v.frame = r }
        }
        if let s = search {
            s.isHidden = geom.search.width <= 0
            if geom.search.width > 0 { s.frame = geom.search }
        }
        updateChip.place(left: from, layout: geom.layout)
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        // 단추 묶음의 판: 칸 나누기(메뉴가 열려 있으면 옅은 강조 색), 새 폴더·숨김 항목, 접힌 돋보기
        let track = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? Pal.window : Pal.control
        func plate(_ r: CGRect, _ color: NSColor) {
            guard r.width > 0 else { return }
            color.setFill()
            NSBezierPath(roundedRect: r, xRadius: Tok.toolR, yRadius: Tok.toolR).fill()
        }
        plate(geom.layout, layoutOpen ? Pal.accentSoft : track)
        plate(geom.tools, track)
        // 칸 나누기의 아래 꺾쇠 (단추 그림은 지금 모양만. 꺾쇠는 옅게: Windows와 같다)
        if geom.layout.width > 0, let chev = Icons.image("chevron-down", size: 12) {
            let tint = layoutOpen ? Pal.chipText : Pal.faint
            let r = NSRect(x: geom.layout.maxX - 20 + 1, y: geom.layout.midY - 6 + 1, width: 12, height: 12)
            let art = NSImage(size: r.size, flipped: false) { b in
                chev.draw(in: b)
                tint.set()
                b.fill(using: .sourceAtop)
                return true
            }
            art.draw(in: r)
        }
    }

    /// 빈 곳을 끌면 창이 움직이고, 두 번 누르면 맥의 제목 막대처럼 (설정: 확대·최소화·아무것도 하지 않음)
    override func mouseDown(with event: NSEvent) {
        guard let win = window else { return }
        guard event.clickCount == 2 else { return win.performDrag(with: event) }
        switch UserDefaults.standard.string(forKey: "AppleActionOnDoubleClick") {
        case "Minimize": win.performMiniaturize(nil)
        case "None": break
        default: win.performZoom(nil)
        }
    }

    /// 신호등 단추의 오른쪽 끝 (이 막대의 좌표. 창에 없으면 0)
    private var lightsRight: CGFloat {
        guard let zoom = window?.standardWindowButton(.zoomButton), let sup = zoom.superview else { return 0 }
        return convert(sup.convert(zoom.frame, to: nil), from: nil).maxX
    }

    override func accessibilityChildren() -> [Any]? {
        ((showsCompact ? [compact] : []) + (updateChip.isHidden ? [] : [updateChip.press, updateChip.close]) + [layoutButton, newFolderButton, hiddenButton] as [NSView] + (search.map { [$0] } ?? [])).filter { !$0.isHidden }
    }

    /// 확인용: 단추 자리 (폭 0은 없는 단추)
    var debugGeom: Geom.Toolbar { layoutSubtreeIfNeeded(); return geom }
}

/// 메인 창. macOS 15까지는 신호등 자리를 잡으려고 비워 둔 시스템 도구 막대가 그 밑의 작업 막대를 덮어 누르기를 가로챈다
/// (macOS 26부터는 밑으로 지나간다). 그 자리의 누르기를 작업 막대의 단추에 직접 넘긴다.
/// 막대의 빈 곳(끌어서 창 옮기기, 두 번 누르기), 신호등 단추, 사이드바 위쪽은 맥에 맡긴다
final class MainWindow: NSWindow {
    weak var workbar: Workbar?
    /// 누르기를 직접 넘겨받은 것: 단추를 뗄 때까지 끌기와 떼기도 여기로 보낸다
    private weak var pressed: NSView?

    /// 도구 막대가 가로챈 자리(창 좌표)면 그 밑의 작업 막대에서 누르기를 받을 것. 맥이 알아서 넘기는 자리면 없음
    func coveredTarget(at p: NSPoint) -> NSView? {
        guard let bar = workbar, bar.window === self, let sup = bar.superview, let content = contentView, let theme = content.superview,
              let front = theme.hitTest(theme.convert(p, from: nil)), !front.isDescendant(of: content), !(front is NSControl) else { return nil }
        let v = bar.hitTest(sup.convert(p, from: nil))
        return v === bar ? nil : v
    }

    override func sendEvent(_ event: NSEvent) {
        switch event.type {
        case .leftMouseDown:
            pressed = nil
            guard attachedSheet == nil, let v = coveredTarget(at: event.locationInWindow) else { break }
            // 뒤에 있던 창의 첫 누르기는 창을 앞으로 가져오기만 한다 (맥의 다른 단추와 같다)
            let wasKey = isKeyWindow
            if !wasKey { makeKeyAndOrderFront(nil) }
            guard wasKey || v.acceptsFirstMouse(for: event) else { return }
            if v.acceptsFirstResponder, firstResponder !== v { makeFirstResponder(v) }
            pressed = v
            return v.mouseDown(with: event)
        case .leftMouseDragged:
            if let v = pressed { return v.mouseDragged(with: event) }
        case .leftMouseUp:
            if let v = pressed {
                pressed = nil
                return v.mouseUp(with: event)
            }
        case .rightMouseDown:
            if attachedSheet == nil, let v = coveredTarget(at: event.locationInWindow) { return v.rightMouseDown(with: event) }
        default: break
        }
        super.sendEvent(event)
    }
}
