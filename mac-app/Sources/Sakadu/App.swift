import AppKit
import AVFoundation
import Quartz
import ScreenCaptureKit

/// 앱 시작과 메뉴 막대. 메뉴 동작은 대상 없이(응답 사슬) 보내 메인 창(MainWindowController)이 받는다.
/// 단축키는 Finder 관례와 시안(app.js)의 키 지도를 따른다.
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var main: MainWindowController?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let args = CommandLine.arguments
        // 자체 시험은 임시 설정 폴더를 쓰고, 그림 찍기는 사용자의 설정을 읽기만 한다 (둘 다 사용자의 설정 파일에 쓰지 않는다)
        if args.contains("--selftest") { WorkspaceStore.useTestingFolder(SelfTest.configFolder) }
        // --snapshot … --config 폴더: 그 폴더의 설정 파일로 찍는다 (그룹 있는 즐겨찾기처럼 꾸민 모습)
        if args.contains("--snapshot"), let i = args.firstIndex(of: "--config"), args.indices.contains(i + 1) { WorkspaceStore.useTestingFolder(args[i + 1]) }
        // --snapshot … --font 글꼴: 그 글꼴로 찍는다 (그림 찍기는 사용자의 글꼴 설정을 따르지 않는다)
        if args.contains("--snapshot"), let i = args.firstIndex(of: "--font"), args.indices.contains(i + 1) { TypeStyle.setFamily(args[i + 1]) }
        let w = MainWindowController(persists: !args.contains("--snapshot"))
        main = w
        NSApp.mainMenu = buildMenu(workspaces: w.workspaceList)
        w.onWorkspacesChange = { [weak self, weak w] in
            guard let self, let w else { return }
            fillWorkspaceMenu(w.workspaceList)
            settings.model?.refreshSpaces()
        }
        w.onSideChange = { [weak self] in self?.settings.model?.refreshSide() }
        w.onLinkSettings = { [weak self] in self?.showLinkSettings() }
        // 맥의 강조 색이 바뀌면: 설정의 강조 색이 "system"(맥 강조 색)일 때 다시 칠한다
        NotificationCenter.default.addObserver(forName: NSColor.systemColorsDidChangeNotification, object: nil, queue: .main) { [weak w] _ in
            MainActor.assumeIsolated { if Pal.systemAccentChanged() { w?.redrawAll() } }
        }
        // 그림 찍기는 사용자의 테마를 따르지 않는다 (찍는 쪽이 밝게·어둡게를 정한다)
        if !args.contains("--snapshot") {
            w.applyLook()
            w.applyFont()
        }
        w.showWindow(nil)
        // 확인용 실행(자체 시험, 그림 찍기)은 앞으로 나오지 않는다: 사용자가 하던 일을 가리지 않게.
        // 실제 창을 찍는 --real은 Snapshot이 스스로 앞으로 가져온다
        if !args.contains("--selftest") && !args.contains("--snapshot") { NSApp.activate() }
        // 앞서 끈 사카두가 압축 파일에서 꺼내 두고 간 임시 폴더를 치운다 (디스크를 보므로 뒷줄에서)
        DispatchQueue.global(qos: .utility).async { Archive.cleanOld() }
        // 켜면서 넘겨받은 경로: 지난 화면을 되살린 뒤에 새 탭으로 연다
        if !pendingOpen.isEmpty {
            w.openExternal(pendingOpen)
            pendingOpen = []
        }
        startUpdates(w)
        Snapshot.runIfAsked(window: w)
        SelfTest.runIfAsked(window: w)
    }

    /// 새 버전 알림을 작업 막대의 칩과 잇고, 확인을 시작한다
    private func startUpdates(_ w: MainWindowController) {
        let chip = w.panes.workbar.updateChip
        chip.press.onPress = { Updater.shared.press() }
        chip.close.onPress = { Updater.shared.later() }
        Updater.shared.onStage = { [weak chip] in chip?.show($0) }
        // 설정 창이 떠 있으면 그 안에 보인다 (Windows와 같다)
        Updater.shared.onNote = { [weak self, weak w] text in
            if self?.settings.isVisible != true { w?.panes.active.toast.show(text, sticky: true) }
        }
        Updater.shared.start()
    }

    /// 창이 생기기 전에 넘어온 경로 (꺼져 있을 때 Dock 아이콘에 놓거나 `open -a`로 켠 경우: 맥은 켜기를 마치기 전에 넘긴다)
    private(set) var pendingOpen: [String] = []

    /// 바깥에서 넘어온 경로를 연다: Dock 아이콘에 놓기, Finder의 다음으로 열기(폴더), `open -a 사카두 경로`.
    /// 폴더를 열 수 있다는 것은 Info.plist의 CFBundleDocumentTypes(public.folder, Alternate)로 알린다: 기본 폴더 앱(Finder)은 그대로다.
    /// 앞으로 가져오기는 맥이 한다 (Dock·Finder는 앞으로, `open -g`는 뒤에 둔다): 여기서 따로 앞으로 가져오지 않는다
    func application(_ application: NSApplication, open urls: [URL]) {
        let paths = urls.filter(\.isFileURL).map(\.path)
        guard let main else { pendingOpen += paths; return }
        main.openExternal(paths)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    /// 끄려 할 때 파일 작업(복사·옮기기 …)이 남아 있으면 다 끝난 뒤에 끈다:
    /// 도중에 끄면 맡은 일이 말없이 버려지고, 복사하던 것의 임시 파일이 남을 수 있다
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        Self.quitGate { NSApp.reply(toApplicationShouldTerminate: true) }
    }

    /// 지금 꺼도 되면 .terminateNow. 파일 작업이 남았으면 .terminateLater를 주고 다 끝났을 때 later를 부른다
    static func quitGate(later: @escaping @MainActor () -> Void) -> NSApplication.TerminateReply {
        FileDesk.shared.waitUntilIdle(later) ? .terminateLater : .terminateNow
    }

    /// 끌 때: 지금 화면을 지금 작업 공간에 적어 저장한다
    func applicationWillTerminate(_ notification: Notification) { main?.saveNow() }

    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    // ── 메뉴 막대 ──

    private func buildMenu(workspaces: [WorkspaceInfo]) -> NSMenu {
        let bar = NSMenu()

        let app = submenu(bar, "사카두")
        app.addItem(withTitle: "사카두에 관하여", action: #selector(showAbout(_:)), keyEquivalent: "").target = self
        app.addItem(.separator())
        app.addItem(withTitle: "설정…", action: #selector(showSettings(_:)), keyEquivalent: ",").target = self
        app.addItem(.separator())
        let services = NSMenu()
        app.addItem(withTitle: "서비스", action: nil, keyEquivalent: "").submenu = services
        NSApp.servicesMenu = services
        app.addItem(.separator())
        app.addItem(withTitle: "사카두 가리기", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        add(app, "기타 가리기", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option])
        app.addItem(withTitle: "모두 보기", action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: "사카두 종료", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")

        let file = submenu(bar, "파일")
        add(file, "새 탭", #selector(MainWindowController.newTab(_:)), "t")
        add(file, "닫은 탭 다시 열기", #selector(MainWindowController.reopenClosedTab(_:)), "t", [.command, .shift])
        add(file, "열기", #selector(MainWindowController.openSelection(_:)), "o")
        add(file, "훑어보기", #selector(MainWindowController.quickLook(_:)), "y")
        file.addItem(.separator())
        add(file, "새 폴더", #selector(MainWindowController.newFolder(_:)), "n", [.command, .shift])
        add(file, "이름 바꾸기", #selector(MainWindowController.renameSelection(_:)), "")
        add(file, "복제", #selector(MainWindowController.duplicateSelection(_:)), "d")
        add(file, "압축하기", #selector(MainWindowController.zipSelection(_:)), "")
        add(file, "압축 풀기", #selector(MainWindowController.unzipSelection(_:)), "")
        // ⌃⌘P: Windows의 Ctrl+P 자리. ⌘P는 맥 관례로 프린트라 비워 두고, 사이드바 고정(⌃⌘T)과 같은 ⌃⌘ 묶음에 둔다
        add(file, "맨 위에 고정", #selector(MainWindowController.toggleTop(_:)), "p", [.control, .command])
        // ⌃⌘H: Windows의 Ctrl+Shift+H 자리 (#191). ⇧⌘H는 맥에서 홈으로 가기라 ⌃⌘ 묶음에 둔다
        add(file, "숨기기", #selector(MainWindowController.toggleHiddenItems(_:)), "h", [.control, .command])
        add(file, "즐겨찾기에 추가", #selector(MainWindowController.addFavorite(_:)), "", [])
        add(file, "휴지통으로 이동", #selector(MainWindowController.moveToTrash(_:)), "\u{8}")
        file.addItem(.separator())
        add(file, "탭 닫기", #selector(MainWindowController.closeTabOrWindow(_:)), "w")
        add(file, "윈도우 닫기", #selector(MainWindowController.closeWindow(_:)), "w", [.command, .shift])

        let edit = submenu(bar, "편집")
        add(edit, "실행 취소", Selector(("undo:")), "z")
        add(edit, "실행 복귀", Selector(("redo:")), "z", [.command, .shift])
        edit.addItem(.separator())
        add(edit, "오려두기", #selector(NSText.cut(_:)), "x")
        add(edit, "복사하기", #selector(NSText.copy(_:)), "c")
        add(edit, "경로 복사", #selector(MainWindowController.copyPaths(_:)), "c", [.command, .option])
        add(edit, "붙여넣기", #selector(NSText.paste(_:)), "v")
        add(edit, "여기로 옮기기", #selector(PaneViewController.pasteMove(_:)), "v", [.command, .option])
        add(edit, "전체 선택", #selector(NSText.selectAll(_:)), "a")
        edit.addItem(.separator())
        add(edit, "찾기", #selector(MainWindowController.find(_:)), "f")
        add(edit, "지금 폴더에서 찾기", #selector(MainWindowController.findHere(_:)), "f", [.command, .option])
        add(edit, "이 폴더에서 거르기", #selector(MainWindowController.filterHere(_:)), "f", [.command, .shift])

        let view = submenu(bar, "보기")
        add(view, "아이콘", #selector(MainWindowController.viewIcons(_:)), "1")
        add(view, "목록", #selector(MainWindowController.setViewStop(_:)), "2", tag: ViewStop.list.rawValue)
        add(view, "간단히", #selector(MainWindowController.setViewStop(_:)), "3", tag: ViewStop.compact.rawValue)
        view.addItem(.separator())
        add(view, "크게", #selector(MainWindowController.zoomIn(_:)), "+")
        let zoomInAlt = add(view, "크게", #selector(MainWindowController.zoomIn(_:)), "=")
        zoomInAlt.isHidden = true
        zoomInAlt.allowsKeyEquivalentWhenHidden = true
        add(view, "작게", #selector(MainWindowController.zoomOut(_:)), "-")
        view.addItem(.separator())
        view.addItem(withTitle: "정렬 기준", action: nil, keyEquivalent: "").submenu = MainWindowController.sortMenu(target: nil)
        view.addItem(withTitle: "분류 방법", action: nil, keyEquivalent: "").submenu = MainWindowController.groupMenu(target: nil)
        view.addItem(.separator())
        for l in PaneLayout.allCases {
            add(view, l.name, #selector(MainWindowController.setLayout(_:)), "\(l.rawValue)", [.command, .option], tag: l.rawValue)
        }
        view.addItem(.separator())
        add(view, "명령 메뉴", #selector(MainWindowController.showCommands(_:)), "k")
        view.addItem(.separator())
        add(view, "트리 보기", #selector(MainWindowController.toggleListTree(_:)), "", [])
        add(view, "숨김 파일 보기", #selector(MainWindowController.toggleHidden(_:)), ".", [.command, .shift])
        add(view, "링크 함께 보기", #selector(MainWindowController.toggleLinkZones(_:)), "", [])
        add(view, "사이드바 보기", #selector(MainWindowController.togglePanel(_:)), "s", [.command, .control])
        add(view, "미리 보기 창", #selector(MainWindowController.togglePreviewPane(_:)), "p", [.option])
        add(view, "미리 보기 카드", #selector(MainWindowController.toggleCard(_:)), "", [])
        add(view, "다시 읽기", #selector(MainWindowController.reloadFolder(_:)), "r")

        let go = submenu(bar, "이동")
        add(go, "뒤로", #selector(MainWindowController.goBack(_:)), "[")
        add(go, "앞으로", #selector(MainWindowController.goForward(_:)), "]")
        let up = add(go, "위 폴더", #selector(MainWindowController.goUp(_:)), String(UnicodeScalar(NSUpArrowFunctionKey)!))
        up.keyEquivalentModifierMask = .command
        add(go, "경로 입력", #selector(MainWindowController.typePath(_:)), "l")
        go.addItem(.separator())
        add(go, "홈", #selector(MainWindowController.goPlace(_:)), "h", [.command, .shift], tag: 0)
        add(go, "데스크탑", #selector(MainWindowController.goPlace(_:)), "d", [.command, .shift], tag: 1)
        add(go, "다운로드", #selector(MainWindowController.goPlace(_:)), "l", [.command, .option], tag: 2)
        add(go, "응용 프로그램", #selector(MainWindowController.goPlace(_:)), "a", [.command, .shift], tag: 3)
        add(go, "문서", #selector(MainWindowController.goPlace(_:)), "o", [.command, .shift], tag: 4)

        workspaceMenu = submenu(bar, "작업 공간")
        fillWorkspaceMenu(workspaces)

        let window = submenu(bar, "윈도우")
        window.addItem(withTitle: "최소화", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        window.addItem(withTitle: "확대/축소", action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        window.addItem(.separator())
        add(window, "다음 탭 보기", #selector(MainWindowController.nextTab(_:)), "\t", [.control])
        add(window, "이전 탭 보기", #selector(MainWindowController.previousTab(_:)), "\t", [.control, .shift])
        add(window, "다음 칸", #selector(MainWindowController.nextPane(_:)), String(UnicodeScalar(NSRightArrowFunctionKey)!), [.option, .command])
        add(window, "이전 칸", #selector(MainWindowController.previousPane(_:)), String(UnicodeScalar(NSLeftArrowFunctionKey)!), [.option, .command])
        NSApp.windowsMenu = window

        let help = submenu(bar, "도움말")
        NSApp.helpMenu = help
        return bar
    }

    private var workspaceMenu: NSMenu?

    /// 메뉴 막대의 작업 공간 메뉴: 공간들(⌃1~9), 그 아래에 만들기·이름 바꾸기·지우기. 목록이 바뀔 때마다 다시 채운다
    private func fillWorkspaceMenu(_ workspaces: [WorkspaceInfo]) {
        guard let ws = workspaceMenu else { return }
        ws.removeAllItems()
        let names = workspaces.isEmpty ? [WorkspaceInfo(name: "기본", color: "", pins: [])] : workspaces
        for (i, w) in names.enumerated() {
            let item = add(ws, w.name, #selector(MainWindowController.pickWorkspace(_:)), i < 9 ? "\(i + 1)" : "", [.control], tag: i)
            item.image = WorkspaceSwitch.tile(color: Pal.workspace(w.color), side: 16, icon: w.icon, builtin: w.builtin)
        }
        ws.addItem(.separator())
        add(ws, "고정하기", #selector(MainWindowController.togglePin(_:)), "t", [.control, .command])
        ws.addItem(.separator())
        for (title, action) in WorkspaceCommands.items { add(ws, title, action, "", []) }
    }

    private func submenu(_ bar: NSMenu, _ title: String) -> NSMenu {
        let m = NSMenu(title: title)
        let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        item.submenu = m
        bar.addItem(item)
        return m
    }

    @discardableResult
    private func add(_ menu: NSMenu, _ title: String, _ action: Selector, _ key: String, _ mods: NSEvent.ModifierFlags = .command, tag: Int = 0) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = mods
        item.tag = tag
        menu.addItem(item)
        return item
    }

    let settings = SettingsWindow()

    /// 설정… ⌘,
    @objc func showSettings(_ sender: Any?) {
        if !settings.isVisible { Updater.shared.forgetByHand() }
        settings.show {
            SettingsModel(indexAtStartup: SearchIndex.wanted, save: { SearchIndex.setWanted($0) },
                          onChange: { [weak self] on in self?.main?.search.startupIndexingChanged(on) },
                          places: .disk, onPlaces: { [weak self] in self?.main?.search.placesChanged() },
                          spaces: main?.workspaceDesk ?? .none, side: main?.sideDesk)
        }
    }

    /// 설정 › 링크의 그림판을 연다 (사이드바의 링크 머리글, 시작 화면의 카드)
    func showLinkSettings() {
        showSettings(nil)
        guard let model = settings.model else { return }
        model.page = .links
        model.linkNote = nil
        model.refreshLinks()
    }

    @objc private func showAbout(_ sender: Any?) {
        NSApp.orderFrontStandardAboutPanel(options: [
            .applicationName: "사카두",
            .applicationVersion: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? Core.version,
            .version: "Rust 공용 코드 \(Core.version)",
        ])
    }
}

/// 확인용 그림: `--snapshot <PNG> [--stop <0-5>] [--layout <1-5>] [--rename] [--note 말]`이면 창을 그려 PNG로 남기고 끝낸다 (화면 녹화 권한 없이 창만 그린다).
/// 유리 효과(사이드바 바탕)는 실제 화면과 조금 다를 수 있다.
/// `--real`을 더하면 화면에 실제로 보이는 창을 찍는다 (화면 녹화 권한이 있고 맥이 잠기지 않았을 때). 유리 효과·창 테두리까지 실제와 같다
enum Snapshot {
    /// 기본 아이콘을 모두 늘어놓은 그림: 공간 색 판 위의 그림과 그 아래 이름
    static func iconSheet(dark: Bool) -> Data {
        let all = WorkspaceStore.builtinIcons
        var rows: [[BuiltinIcon]] = []
        for icon in all {
            if icon.groupStart || rows.isEmpty || rows[rows.count - 1].count == 10 { rows.append([]) }
            rows[rows.count - 1].append(icon)
        }
        // 위쪽: 앱 아이콘 세트 전체(공용 표의 ws- 아닌 것)와 화면 나누기·보기 그림을 16과 32로 (이웃과 굵기·크기를 견준다)
        let appIcons = Icons.names.filter { !$0.hasPrefix("ws-") }
        let drawn: [NSImage] = (0..<5).map { Icons.layout(UInt8($0)) } + ([.huge, .large, .medium, .small, .list, .details] as [Icons.View]).map { Icons.view($0) }
        let perRow = 10, setCell = NSSize(width: 84, height: 72)
        let setRows = (appIcons.count + drawn.count + perRow - 1) / perRow
        let cell = NSSize(width: 84, height: 80), pad: CGFloat = 16
        let top = setCell.height * CGFloat(setRows) + pad
        let size = NSSize(width: cell.width * 10 + pad * 2, height: top + cell.height * CGFloat(rows.count) + pad * 2)
        let image = NSImage(size: size, flipped: true) { _ in
            (dark ? NSColor(white: 0.12, alpha: 1) : NSColor.white).setFill()
            NSRect(origin: .zero, size: size).fill()
            let ink = dark ? NSColor(white: 0.9, alpha: 1) : NSColor(white: 0.1, alpha: 1)
            let names = appIcons + Array(repeating: "", count: drawn.count)
            for (i, name) in names.enumerated() {
                let o = NSPoint(x: pad + CGFloat(i % perRow) * setCell.width, y: pad + CGFloat(i / perRow) * setCell.height)
                let small = name.isEmpty ? drawn[i - appIcons.count] : Icons.image(name, color: ink)
                let big = name.isEmpty ? nil : Icons.image(name, size: 32, color: ink)
                let tinted = small.map { img -> NSImage in
                    guard img.isTemplate else { return img }
                    return NSImage(size: img.size, flipped: false) { r in
                        img.draw(in: r)
                        ink.set()
                        r.fill(using: .sourceAtop)
                        return true
                    }
                }
                tinted?.draw(in: NSRect(x: o.x + 8, y: o.y + 8, width: tinted?.size.width ?? 16, height: 16), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
                big?.draw(in: NSRect(x: o.x + 36, y: o.y, width: 32, height: 32), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
                let label = NSAttributedString(string: name.isEmpty ? "(그림)" : name, attributes: [.font: NSFont.systemFont(ofSize: 10), .foregroundColor: ink])
                label.draw(at: NSPoint(x: o.x + (setCell.width - min(setCell.width, label.size().width)) / 2, y: o.y + 40))
            }
            let colors = ["blue", "purple", "orange", "green", "pink", "teal"]
            for (y, row) in rows.enumerated() {
                for (x, icon) in row.enumerated() {
                    let o = NSPoint(x: pad + CGFloat(x) * cell.width, y: top + pad + CGFloat(y) * cell.height)
                    let tile = WorkspaceSwitch.tile(color: Pal.workspace(colors[y % colors.count]), side: 40, builtin: icon.id)
                    tile.draw(in: NSRect(x: o.x + (cell.width - 40) / 2, y: o.y, width: 40, height: 40), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
                    let text = NSAttributedString(string: icon.name, attributes: [.font: NSFont.systemFont(ofSize: 12), .foregroundColor: dark ? NSColor.white : NSColor.black])
                    text.draw(at: NSPoint(x: o.x + (cell.width - text.size().width) / 2, y: o.y + 46))
                }
            }
            return true
        }
        guard let tiff = image.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff) else { return Data() }
        return rep.representation(using: .png, properties: [:]) ?? Data()
    }

    static func runIfAsked(window w: MainWindowController) {
        let args = CommandLine.arguments
        func value(_ name: String) -> String? { args.firstIndex(of: name).flatMap { args.indices.contains($0 + 1) ? args[$0 + 1] : nil } }
        guard let out = value("--snapshot") else { return }
        // --icon-sheet: 창 대신 아이콘 판 (위: 앱 아이콘 세트, 아래: 고를 수 있는 작업 공간 기본 아이콘을 묶음마다 줄을 바꿔)
        if args.contains("--icon-sheet") {
            try? iconSheet(dark: args.contains("--dark")).write(to: URL(fileURLWithPath: out))
            exit(0)
        }
        let real = args.contains("--real")
        if real {
            // 맨 앞으로 (Stage Manager에서는 가운데로). 뒤에 있으면 옆 줄의 작은 미리 보기가 찍힌다
            NSApp.activate(ignoringOtherApps: true)
            w.window?.makeKeyAndOrderFront(nil)
        }
        if let l = value("--layout").flatMap(Int.init).flatMap(PaneLayout.init(rawValue:)) {
            let item = NSMenuItem()
            item.tag = l.rawValue
            w.setLayout(item)
        }
        if let s = value("--stop").flatMap(Int.init).flatMap(ViewStop.init(rawValue:)) { w.panes.active.setStop(s) }
        if args.contains("--dark") { NSApp.appearance = NSAppearance(named: .darkAqua) }
        // --open 경로: 그 폴더(압축 파일 안도)를 연 모습
        if let path = value("--open") { w.panes.active.go(path) }
        // --group 번호: 분류 방법 (1 이름, 2 수정한 날짜, 3 종류, 4 크기, 5 만든 날짜). --top 이름: 지금 폴더에서 그 이름을 맨 위에 고정한 모습.
        // 고정은 설정 폴더에 적힌다: --config 폴더와 함께 써서 사용자의 설정을 건드리지 않는다
        if let g = value("--group").flatMap(UInt8.init).flatMap(GroupKey.init(rawValue:)) { w.panes.active.setGroup(g) }
        // --search 검색어: 시험 폴더를 훑게 하고 찾기를 연 모습 (--search-root 폴더를 주면 그 폴더를). 빈 검색어면 안내.
        // --search-here를 더하면 지금 폴더로 좁힌 모습
        var demo: String?
        if let q = value("--search") {
            let root = value("--search-root") ?? SelfTest.makeDemoFolder("snapshot")
            if value("--search-root") == nil { demo = root }
            w.search.roots = [root]
            if args.contains("--search-here") { w.findHere(nil) } else { w.find(nil) }
            w.search.index?.settle(ms: 10_000)
            if !q.isEmpty, let editor = w.search.box.field.currentEditor() { editor.insertText(q) }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
            // --preview-pane: 오른쪽 미리 보기 창을 연 모습 (⌥P)
            if args.contains("--preview-pane"), !w.panes.previewOpen { w.togglePreviewPane(nil) }
            if args.contains("--select") { w.panes.active.selectFirstRows(3) }
            // --pick 이름: 지금 폴더에서 그 이름 하나를 고른 모습 (미리 보기 카드)
            if let name = value("--pick") { SelfTest.pick(name, in: w.panes.active) }
            // --filter 글자: 지금 폴더를 그 글자로 거른 모습 (걸러 보기)
            if let text = value("--filter") {
                w.filterHere(nil)
                w.panes.active.debugTypeFilter(text)
            }
            if let name = value("--top"), value("--config") != nil {
                SelfTest.pick(name, in: w.panes.active)
                if w.panes.active.topState == false { w.toggleTop(nil) }
                w.panes.active.select(rows: [])
                w.panes.active.toast.hide()
            }
            // --start-keys 수: 시작 화면(--open ::start)에서 ↓를 그만큼 누른 모습 (키보드 테두리)
            if let n = value("--start-keys").flatMap(Int.init) {
                w.panes.active.focus()
                for _ in 0...n { w.panes.active.startView.debugKey("down") }
            }
            // --scroll-end: 목록을 끝까지 내린 모습 (고정한 줄이 위에 남는지)
            if args.contains("--scroll-end") { w.panes.active.debugScrollToEnd() }
            // --rename: 첫 줄의 이름 고치기 칸, --note 말: 알림
            if args.contains("--rename") {
                w.panes.active.selectFirstRows(1)
                w.panes.active.renameSelection()
            }
            // --note 말 [--undo]: 알림 (--undo면 되돌리기 단추를 붙인 모습)
            if let note = value("--note") { w.panes.active.toast.show(note, undo: CommandLine.arguments.contains("--undo") ? {} : nil) }
            // --update 단계(ready·getting·failed): 새 버전 알림이 떠 있는 모습
            if let stage = value("--update"), !["latest", "unknown"].contains(stage), let v = UpdateVersion(newerIn: UpdateRule.latestURL.replacingOccurrences(of: "latest", with: "tag/v99.0.0")) {
                let offer = UpdateWork.Offer(version: v, sum: "")
                Updater.shared.debugShow(stage == "getting" ? .getting(42) : stage == "failed" ? .failed : .ready(v), offer: offer)
            }
            // --rename-space: 작업 공간 이름을 고치는 모습
            if args.contains("--rename-space") { w.renameWorkspace(nil) }
            // 접어 둔 패널을 잠시 띄운 모습 (세션에 side=none이 적힌 설정으로)
            if args.contains("--float") {
                w.floatPanel()
                // 실제 마우스는 보지 않는다 (패널 밖이면 찍기 전에 닫힌다): 카드 가운데에 있는 것으로
                w.mouseInWindow = {
                    let r = w.panes.view.convert(w.panelCard.contentFrame, to: nil)
                    return NSPoint(x: r.midX, y: r.midY)
                }
            }
            if let note = value("--progress") { w.panes.active.toast.showProgress(note) {} }
            // --commands 글자: 명령 메뉴를 열고 그 글자를 친 모습 (빈 글자면 치기 전)
            if let typed = value("--commands") {
                w.showCommands(nil)
                if !typed.isEmpty { w.commands.view?.debugType(typed) }
            }
            // --settings: 설정 창을 찍는다 (사용자의 설정을 읽기만 한다)
            let app = NSApp.delegate as? AppDelegate
            if args.contains("--settings") { app?.showSettings(nil) }
            // --settings --update latest·unknown: '지금 확인'을 누른 뒤의 모습
            if let stage = value("--update"), ["latest", "unknown"].contains(stage) { Updater.shared.debugAnswer(stage == "latest" ? .latest : .unknown, byHand: true) }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                guard let win = args.contains("--settings") ? app?.settings.debugWindow : w.window, let frame = win.contentView?.superview else { exit(1) }
                for p in w.panes.panes { FileHandle.standardError.write("칸 \(p.debugColumns)\n".data(using: .utf8)!) }
                FileHandle.standardError.write("찾기 칸 \(w.search.box.frame) 입력 \(w.search.box.field.frame) 펼침=\(w.search.box.expanded) 바탕=\(String(describing: w.search.box.superview?.className)) \(w.search.box.superview?.frame ?? .zero)\n".data(using: .utf8)!)
                for x in NSApp.windows { FileHandle.standardError.write("창 \(x.className) \(x.frame) 보임=\(x.isVisible)\n".data(using: .utf8)!) }
                if real {
                    let id = CGWindowID(win.windowNumber), scale = win.backingScaleFactor
                    Task {
                        let ok = await RealShot.capture(windowID: id, scale: scale, to: out)
                        if let demo { try? FileManager.default.removeItem(atPath: demo) }
                        exit(ok ? 0 : 1)
                    }
                    return
                }
                frame.layoutSubtreeIfNeeded()
                guard let rep = frame.bitmapImageRepForCachingDisplay(in: frame.bounds) else { exit(1) }
                frame.cacheDisplay(in: frame.bounds, to: rep)
                try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: out))
                if let demo { try? FileManager.default.removeItem(atPath: demo) }
                exit(0)
            }
        }
    }
}

/// 화면에 보이는 창 하나를 찍는다 (ScreenCaptureKit). 그림자는 빼고 창만
nonisolated enum RealShot {
    static func capture(windowID: CGWindowID, scale: CGFloat, to out: String) async -> Bool {
        func say(_ s: String) { FileHandle.standardError.write((s + "\n").data(using: .utf8)!) }
        guard CGPreflightScreenCaptureAccess() else {
            say("화면 녹화 권한이 없어요")
            return false
        }
        do {
            let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
            guard let win = content.windows.first(where: { $0.windowID == windowID }) else {
                say("창이 화면에 없어요 (맥이 잠겼거나 다른 곳에 있음)")
                return false
            }
            let cfg = SCStreamConfiguration()
            cfg.width = Int(win.frame.width * scale)
            cfg.height = Int(win.frame.height * scale)
            cfg.showsCursor = false
            cfg.ignoreShadowsSingleWindow = true
            let image = try await SCScreenshotManager.captureImage(contentFilter: SCContentFilter(desktopIndependentWindow: win), configuration: cfg)
            guard let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else { return false }
            try png.write(to: URL(fileURLWithPath: out))
            say("실제 창 \(Int(win.frame.width))×\(Int(win.frame.height))")
            return true
        } catch {
            say("찍지 못했어요: \(error.localizedDescription)")
            return false
        }
    }
}

/// 확인용 동작 시험: `--selftest`면 실제 창에서 이동·탭·정렬·훑어보기를 해 보고 결과를 찍은 뒤 끝낸다 (실패가 있으면 1로 끝난다)
enum SelfTest {
    /// 시험 동안 쓰는 설정 폴더 (작업 공간·세션 파일이 여기에 쓰인다. 끝나면 지운다)
    static let configFolder = NSTemporaryDirectory() + "sakadu-selftest-config-\(ProcessInfo.processInfo.processIdentifier)"

    static func runIfAsked(window w: MainWindowController) {
        guard CommandLine.arguments.contains("--selftest") else { return }
        // 파일 작업 시험은 가짜 휴지통과 따로 둔 클립보드만 쓴다 (임시 폴더 밖을 건드리려 하면 멈춘다)
        FileDesk.testing()
        FileClipboard.board = NSPasteboard(name: .init("io.github.noddish.sakadu.selftest"))
        // 확인 창은 시험 동안 띄우지 않는다 (맥이 잠겨 있으면 답할 수 없다). 묻는 시험은 그때만 가짜 답을 끼운다
        PaneViewController.confirmExtension = { _, _ in true }
        PaneViewController.confirmOpenMany = { _ in true }
        Task { @MainActor in
            var failed = 0
            func check(_ name: String, _ ok: Bool) {
                print("\(ok ? "통과" : "실패")  \(name)")
                if !ok { failed += 1 }
            }
            // 느린 기계(자동 빌드의 Intel 맥)에서는 정해 둔 기다림이 모자라 멀쩡한 동작도 실패로 보인다: SAKADU_SELFTEST_WAIT=2면 두 배로 기다린다
            let slow = max(1, ProcessInfo.processInfo.environment["SAKADU_SELFTEST_WAIT"].flatMap(Double.init) ?? 1)
            func wait(_ s: Double = 0.6) async { try? await Task.sleep(for: .seconds(s * slow)) }
            await wait()
            await firstRunChecks(w, check: check, wait: wait)
            // 뒤의 시험들은 홈을 연 새 한 칸에서 시작한다
            let home = NSHomeDirectory()
            w.panes.show(ScreenState(layout: .one, active: 0, showHidden: false, panes: [PaneScreen(tabs: [home], active: 0)]))
            let p = w.panes.active
            await wait()
            // 자동 빌드의 Intel 맥(가상 기계)은 켠 뒤 처음 그릴 때 가상 그래픽 장치가 10초쯤 붙잡기도 한다: 풀린 뒤에 목록이 온다
            for _ in 0..<50 where p.tab.loading { await wait(0.1) }
            check("처음 폴더는 홈", p.tab.path == home)
            check("홈을 Rust로 읽음", (p.tab.listing?.count ?? 0) > 0)
            check("홈은 계정 이름 대신 '홈' (탭·창 제목)", p.tab.title == "홈" && w.window?.title == "홈")
            check("위치 글은 › 로 잇기 (시안)",
                  Fmt.displayPath(home + "/Documents") == "홈 › " + Fmt.displayName(home + "/Documents")
                      && Fmt.displayPath("/Applications") == Fmt.displayName("/") + " › " + Fmt.displayName("/Applications"))
            let gaps = w.sidebar.debugRowGaps
            check("사이드바: 구역 사이에 시안에 없는 틈이 없음", gaps.contains { $0.header } && gaps.allSatisfy { $0.gap == 0 })
            w.window?.contentView?.layoutSubtreeIfNeeded()
            let top = w.sidebar.debugSwitcherTop
            check("사이드바: 작업 공간 메뉴가 신호등 바로 아래 (창 위에서 \(top)pt)", abs(top - 48) < 1)

            p.go("/Applications")
            await wait()
            // 막 켠 느린 맥에서는 읽는 데 걸린다: 그동안은 앞 폴더의 목록이 남아 있다
            for _ in 0..<50 where p.tab.loading { await wait(0.1) }
            check("응용 프로그램으로 이동", p.tab.path == "/Applications" && (p.tab.listing?.count ?? 0) > 0)
            check("창 제목이 따라감", w.window?.title == Fmt.displayName("/Applications"))
            check("앱은 파일로 다룸 (.app)", p.tab.listing.map { l in (0..<l.count).contains { l[$0].isPackage } } ?? false)

            p.goBack()
            await wait()
            check("뒤로 가면 홈", p.tab.path == home)
            check("앞으로 갈 수 있음", p.canGoForward)
            await workbarChecks(w, check: check, wait: wait)
            updateChecks(w, check: check)

            p.newTab()
            await wait(0.3)
            check("새 탭", p.tabs.count == 2 && p.current == 1)
            check("탭이 둘이면 지금 탭에 ×", p.debugShowsClose)
            // 손쉬운 사용: 탭 2 + 닫기 2 + 새 탭 1
            let els = p.debugTabElements
            check("손쉬운 사용: 탭·닫기·새 탭 요소", els.count == 5 && els.filter { $0.accessibilityRole() == .radioButton }.count == 2
                      && els.last?.accessibilityLabel() == "새 탭" && els[2].accessibilityValue() as? Int == 1)
            check("손쉬운 사용: 탭 요소를 누르면 그 탭으로", els[0].accessibilityPerformPress() && p.current == 0)
            check("손쉬운 사용: 요소의 자리가 화면 위에 있음", els.allSatisfy { $0.accessibilityFrame().width > 0 })
            check("손쉬운 사용: 탭·닫기·새 탭 요소가 켜진 것으로 읽힘", els.allSatisfy { $0.isAccessibilityEnabled() })
            p.selectTab(1)
            p.closeTab()
            check("탭 닫기", p.tabs.count == 1)
            check("탭이 하나면 × 없음", !p.debugShowsClose)

            p.goUp()
            await wait()
            check("위 폴더로 가면 온 폴더를 고름", p.selectedItems.first?.path == home)
            let crumbs = p.debugCrumbElements
            check("손쉬운 사용: 경로 조각 요소", crumbs.count >= 2 && crumbs.last?.accessibilityLabel() == p.tab.title)
            check("손쉬운 사용: 사이드바 구역 이름은 고를 수 없음", !w.sidebar.debugCanSelectHeader)
            let tabsBefore = p.tabs.count
            check("손쉬운 사용: 사이드바 줄을 고르고 Return으로 열기", w.sidebar.debugSelectAndOpen(path: home))
            await wait()
            // 사이드바의 폴더는 새 탭에서 열린다 (기본 설정. 자세한 규칙은 sidebarOpenChecks)
            check("사이드바에서 연 폴더로 감 (새 탭에서)", p.tab.path == home && p.tabs.count == tabsBefore + 1)
            p.closeTab()
            p.go(home)
            await wait()
            p.goUp()
            await wait()
            check("손쉬운 사용: 경로 조각 요소를 누르면 그 폴더로", p.debugCrumbElements.first?.accessibilityPerformPress() == true)
            await wait()
            check("경로 조각으로 간 폴더", p.tab.path == "/")

            p.go(home)
            await wait()
            p.sort(by: .modified)
            check("정렬 바꾸기 (고친 날짜, 새것 먼저)", p.tab.sort == SortOrder(key: .modified, desc: true))
            p.sort(by: .name)
            // 보기 › 정렬 기준 (아이콘 보기에서도 바꿀 수 있다)
            let sortMenu = NSApp.mainMenu?.items.compactMap { $0.submenu?.items.first { $0.title == "정렬 기준" }?.submenu }.first
            let bySize = sortMenu?.items.first { $0.title == "크기" }
            p.setStop(.iconM)
            if let bySize { w.sortBy(bySize) }
            check("정렬 기준 메뉴로 아이콘 보기에서 정렬", sortMenu?.items.map(\.title) == ["이름", "수정한 날짜", "만든 날짜", "크기", "종류", "", "오름차순", "내림차순"]
                      && p.tab.sort == SortOrder(key: .size, desc: true) && bySize.map { w.validateMenuItem($0) && $0.state == .on } == true)
            p.setStop(.list)
            // 차례만 고르기: 기준은 그대로
            let up = sortMenu?.items.first { $0.title == "오름차순" }, down = sortMenu?.items.first { $0.title == "내림차순" }
            if let up { w.sortDirection(up) }
            check("정렬 기준 메뉴: 오름차순·내림차순", p.tab.sort == SortOrder(key: .size, desc: false)
                      && up.map { w.validateMenuItem($0) && $0.state == .on } == true && down.map { w.validateMenuItem($0) && $0.state == .off } == true)
            // 만든 날짜: 열 머리글에는 없고 메뉴로 고른다. 날짜 열이 만든 날짜를 보이고, 그 열 머리를 누르면 만든 날짜인 채로 뒤집는다
            let byCreated = sortMenu?.items.first { $0.title == "만든 날짜" }
            if let byCreated { w.sortBy(byCreated) }
            check("만든 날짜로 정렬: 새것 먼저, 날짜 열이 만든 날짜를 보임",
                  p.tab.sort == SortOrder(key: .created, desc: true) && p.debugDateColumn == (title: "만든 날짜", ascending: false)
                      && p.tab.listing.map { l in l.count > 1 && (1..<l.count).allSatisfy { l[$0].isDir != l[$0 - 1].isDir || (l[$0 - 1].created ?? .distantPast) >= (l[$0].created ?? .distantPast) } } == true)
            p.debugClickHeader("date")
            check("만든 날짜로 보는 동안 날짜 열 머리를 누르면 만든 날짜인 채로 뒤집음", p.tab.sort == SortOrder(key: .created, desc: false))
            p.sort(by: .name)
            check("다른 기준으로 돌아가면 날짜 열은 수정한 날짜", p.debugDateColumn == (title: "수정한 날짜", ascending: nil))
            // 빈 곳 우클릭 › 정렬 기준: 메뉴 막대의 것과 같은 줄, 지금 기준에 표시
            let blankSort = p.contextMenu(row: nil)?.items.first { $0.title == "정렬 기준" }?.submenu
            check("빈 곳 우클릭: 정렬 기준 (메뉴 막대와 같은 줄, 지금 기준에 표시)", blankSort?.items.map(\.title) == sortMenu?.items.map(\.title)
                      && blankSort?.items.first.map { ($0.target as? MainWindowController) === w && w.validateMenuItem($0) && $0.state == .on } == true)
            // 우클릭 메뉴
            p.select(rows: [])
            let rowMenu = p.contextMenu(row: 1)?.items.map(\.title) ?? []
            check("우클릭: 누른 줄을 고르고, 휴지통은 맨 끝", p.selectedRows == [1] && rowMenu.first == "열기" && rowMenu.last == "휴지통으로 이동" && rowMenu.contains("이름 바꾸기"))
            p.selectFirstRows(3)
            let many = p.contextMenu(row: 1)
            check("우클릭: 고른 것 가운데 하나를 누르면 선택을 그대로 (이름 바꾸기는 꺼짐)",
                  p.selectedRows == [0, 1, 2] && many?.items.first { $0.title == "이름 바꾸기" }?.isEnabled == false)
            let blank = p.contextMenu(row: nil)?.items.map(\.title) ?? []
            check("우클릭: 빈 곳은 선택을 풀고 폴더 메뉴", p.selectedRows.isEmpty && blank.first == "새 폴더" && blank.contains("붙여넣기"))
            let computer = SidebarViewController.computerPath
            // 폴더 트리는 지금 폴더를 따라 펼친다 (Windows와 같다): 늘 보일 곳이 없으면 홈은 이 Mac › 디스크 › 사용자 아래
            for _ in 0..<30 where !(w.sidebar.computerOpen && w.sidebar.treeReads == 0) { await wait(0.1) }
            let followedHome = w.sidebar.computerOpen && w.sidebar.treeReads == 0
            check("사이드바: 이 Mac은 지금 폴더(홈)를 따라 펼쳐져 있음", followedHome && w.sidebar.debugTree.contains { $0.path == home && $0.depth > 0 })
            w.sidebar.debugClickTwist(path: computer)
            // 접으면 홈은 Global(즐겨찾기) 줄에만 남는다: 그 줄의 메뉴를 본다
            let sideMenu = w.sidebar.debugMenuTitles(path: home)
            check("사이드바: 이 Mac의 접기 표시를 누르면 접혀 디스크 줄이 없음", !w.sidebar.computerOpen && w.sidebar.debugRow(path: "/") == nil
                      && w.sidebar.debugMenuTitles(path: computer) == ["열기", "새 탭에서 열기", "펼치기"])
            w.sidebar.debugClickTwist(path: computer)
            check("사이드바: 이 Mac의 접기 표시를 누르면 펼쳐져 디스크가 한 단 들여 보임", w.sidebar.computerOpen && w.sidebar.debugRow(path: "/") != nil
                      && w.sidebar.debugMenuTitles(path: computer) == ["열기", "새 탭에서 열기", "접기"])
            // 시동 디스크 줄은 트리 줄이라 펼친 채면 접기가 붙는다 (홈을 따라 펼쳐 있다)
            check("우클릭: 사이드바 줄은 열기·새 탭에서 열기 (즐겨찾기 줄은 빼기도), 시동 디스크에 꺼내기 없음",
                  sideMenu == ["열기", "새 탭에서 열기", "", "이름 바꾸기…", "즐겨찾기에서 빼기"] && w.sidebar.debugMenuTitles(path: "/") == ["열기", "새 탭에서 열기", "접기"])
            check("사이드바: 디스크의 남은 자리를 글로", w.sidebar.debugDiskDetails.contains { $0.contains(" 중 ") && $0.hasSuffix(" 남음") })
            w.sidebar.setComputerOpen(false)
            check("사이드바: 이 Mac을 다시 접으면 디스크 줄이 빠짐", w.sidebar.debugRow(path: "/") == nil)
            check("제목 막대에 지금 폴더 경로", w.window?.representedURL?.path == home)

            p.setStop(.iconL)
            await wait(0.3)
            check("아이콘 보기", p.tab.stop == .iconL)
            // 아이콘 보기에서 놓을 폴더는 강조된다 (끝나면 풀린다)
            let cell = IconItem()
            _ = cell.view
            let plain = cell.debugNameFilled
            cell.highlightState = .asDropTarget
            let lit = cell.debugNameFilled
            cell.highlightState = .none
            check("아이콘 보기: 놓을 폴더를 강조하고, 끝나면 풂", !plain && lit && !cell.debugNameFilled)
            // 보기 조절바: 단계 막대가 조절바 너비를 채우고 세로 가운데에 있다 (왼쪽 아래로 쪼그라들지 않는다)
            let stops = ViewStopController(stop: .list) { _ in }
            stops.view.layoutSubtreeIfNeeded()
            let bar = stops.debugSliderFrame
            check("보기 조절바: 단계 막대가 조절바를 채움",
                  stops.view.frame.size == ViewStopController.size && bar.width > ViewStopController.size.width * 0.6 && abs(bar.midY - ViewStopController.size.height / 2) < 4)
            p.stepStop(-10)
            p.setStop(.list)

            p.selectFirstRows(3)
            await wait(0.2)
            let ends = (0..<3).compactMap { p.debugRowEnds($0) }
            check("여러 줄을 고르면 한 덩어리 (맨 위·맨 아래만 둥글게)",
                  ends.count == 3 && ends[0] == (true, false) && ends[1] == (false, false) && ends[2] == (false, true))
            check("보기 단추의 손쉬운 사용 값", p.debugViewValue == p.tab.stop.name)
            // 대비 높이기 모양은 맥 설정에서 켜야만 생긴다 (코드로 강제하면 보통 모양이 온다): 켜져 있을 때만 본다
            var dimNow: NSColor?
            (w.window?.effectiveAppearance ?? NSApp.effectiveAppearance).performAsCurrentDrawingAppearance { dimNow = Pal.dim.usingColorSpace(.sRGB) }
            let dark = w.window?.effectiveAppearance.isDark == true
            // 공용 코드의 색은 f32라 1/255 안에서 같으면 같은 색으로 본다
            func near(_ a: NSColor?, _ hex: UInt32) -> Bool {
                guard let a, let b = Pal.hex(hex).usingColorSpace(.sRGB) else { return false }
                return abs(a.redComponent - b.redComponent) < 0.004 && abs(a.greenComponent - b.greenComponent) < 0.004 && abs(a.blueComponent - b.blueComponent) < 0.004
            }
            if NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast {
                check("대비 높이기를 켜면 흐린 글자가 더 진해짐", near(dimNow, dark ? 0xD2D4D9 : 0x3A3D43))
            } else {
                // Windows와 같은 값 (docs/design-rules.md 2.1의 dim)
                check("흐린 글자 색 (평소): Windows와 같은 dim", near(dimNow, dark ? 0xB8BBC2 : 0x50545C))
                // 선택은 맥의 시스템 색 대신 Windows의 sel 바탕에 sel_text 글자 (기본 파랑)
                var sel: NSColor?, selText: NSColor?, selOff: NSColor?
                (w.window?.effectiveAppearance ?? NSApp.effectiveAppearance).performAsCurrentDrawingAppearance {
                    (sel, selText, selOff) = (Pal.selFill.usingColorSpace(.sRGB), Pal.selText.usingColorSpace(.sRGB), Pal.selInactive.usingColorSpace(.sRGB))
                }
                check("선택 색: Windows와 같은 sel·sel_text·sel_inactive (기본 파랑)", Pal.accentKey == "blue"
                      && near(sel, dark ? 0x23406F : 0xD5E4FD) && near(selText, dark ? 0xF2F4F7 : 0x1B1C1F) && near(selOff, dark ? 0x30333A : 0xE6E8EC))
                print("건너뜀  대비 높이기를 켜면 흐린 글자가 더 진해짐 (맥 설정에서 대비 높이기가 꺼져 있음)")
            }
            // 자리 계산은 Windows와 같은 공용 계산이다 (Geom): 세 칸은 왼쪽 하나와 오른쪽 위아래, 칸 안은 탭 줄·경로 줄·열 머리·목록·아래쪽 줄
            let area = CGRect(x: 8, y: 52, width: 1000, height: 700)
            let three = Geom.paneRects(area: area, split: CGPoint(x: 0.5, y: 0.5), layout: 3)
            check("자리 계산: 세 칸은 Windows 꼴 (왼쪽 하나, 오른쪽 위아래)", three.count == 3 && three[0].height == area.height
                  && three[1].minX == three[2].minX && three[1].maxY < three[2].minY && three[1].minX - three[0].maxX == Tok.gap)
            let g = Geom.pane(CGRect(x: 0, y: 0, width: 800, height: 600))
            check("자리 계산: 칸 안은 탭 줄 44, 경로 줄 28(이동 단추 넷), 열 머리 28, 아래쪽 줄 24", g.head.height == 44 && g.back.minY == g.head.maxY
                  && g.back.height == 28 && [g.back, g.fwd, g.up, g.refresh].allSatisfy { $0.width == 28 } && g.header.minY == g.back.maxY
                  && g.header.height == 28 && g.foot.height == 24 && g.foot.maxY == 600 && g.copy.width > 0)

            p.selectFirstRows(1)
            p.toggleQuickLook()
            await wait(1.2)
            check("Space 훑어보기가 뜸", QLPreviewPanel.sharedPreviewPanelExists() && QLPreviewPanel.shared().isVisible)
            p.toggleQuickLook()
            await wait(0.5)

            // 말: 읽지 못한 폴더, 날짜의 시각, 없는 단축키를 약속하지 않기
            let locked = (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-locked-\(getpid())")
            try? FileManager.default.createDirectory(atPath: locked, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o000])
            p.go(locked)
            await wait()
            check("읽지 못한 폴더는 한국어로 알림", p.debugMessage == "권한이 없어요")
            try? FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: locked)
            try? FileManager.default.removeItem(atPath: locked)
            p.go(home)
            await wait()
            let today = Fmt.date(Date()), yesterday = Fmt.date(Date().addingTimeInterval(-86400))
            check("오늘·어제에 시각을 붙임", (today.hasPrefix("오늘 오전 ") || today.hasPrefix("오늘 오후 ")) && yesterday.hasPrefix("어제 오") && today.contains(":"))
            check("사이드바: 구역 이름이 없고, 고정한 것이 없으면 안내 두 줄 (단축키는 약속하지 않음)",
                  !w.sidebar.debugTitles.contains { $0.contains("⌃⌘T") || ["즐겨찾기", "위치", "고정한 곳", "이 공간에 고정"].contains($0) }
                      && w.sidebar.debugTitles.contains(SidebarViewController.pinHint.title))
            await sidebarLayoutChecks(w, check: check)
            await sidebarTreeChecks(w, check: check, wait: wait)

            w.setLayout({ let i = NSMenuItem(); i.tag = PaneLayout.four.rawValue; return i }())
            await wait()
            check("4칸 나누기", w.panes.panes.count == 4 && w.panes.layout == .four)
            let others = w.panes.panes.filter { $0 !== w.panes.active }
            let high = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
            check("지금 칸만 바탕이 밝고 다른 칸은 가라앉음 (대비 높이기에서는 가라앉히지 않음)",
                  w.panes.active.debugFill == Pal.pane && !others.isEmpty && others.allSatisfy { $0.debugFill == (high ? Pal.pane : Pal.paneSunk) })
            let isDark = w.window?.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            let edge = w.panes.active.debugBorder
            check("지금 칸 테두리: 강조 색을 섞은 1px, 다른 칸은 밝게 없음·어둡게 칸 테두리 색 (Windows와 같다)",
                  edge.width == (high ? 2 : 1) && others.allSatisfy { $0.debugBorder.width == (high ? 2 : isDark ? 1 : 0) }
                  && others.allSatisfy { $0.debugBorder.color != edge.color })
            await keyboardChecks(w, first: p, check: check, wait: wait)
            settingsChecks(check: check)

            w.setLayout({ let i = NSMenuItem(); i.tag = PaneLayout.one.rawValue; return i }())
            await wait(0.3)
            await watchChecks(w, check: check, wait: wait)
            await fileOpsChecks(w, check: check, wait: wait)
            await dragDropChecks(w, check: check, wait: wait)
            await sidebarOpenChecks(w, check: check, wait: wait)
            await externalOpenChecks(w, check: check, wait: wait)
            await filterChecks(w, check: check, wait: wait)
            await tabMenuChecks(w, check: check, wait: wait)
            await startChecks(w, check: check, wait: wait)
            await startPaneChecks(w, check: check, wait: wait)
            await emptyNoticeChecks(w, check: check, wait: wait)
            await topChecks(w, check: check, wait: wait)
            await pinBandChecks(w, check: check, wait: wait)
            await iconPinChecks(w, check: check, wait: wait)
            await groupChecks(w, check: check, wait: wait)
            await listTreeChecks(w, check: check, wait: wait)
            await folderBandChecks(w, check: check, wait: wait)
            await linkChecks(w, check: check, wait: wait)
            await archiveChecks(w, check: check, wait: wait)
            await searchChecks(w, check: check, wait: wait)
            await commandChecks(w, check: check, wait: wait)
            await cardChecks(w, check: check, wait: wait)
            await previewPaneChecks(w, check: check, wait: wait)
            await sessionChecks(w, check: check, wait: wait)
            await splitChecks(w, check: check, wait: wait)
            await spaceSettingsChecks(w, check: check, wait: wait)
            await favoriteGroupChecks(w, check: check, wait: wait)
            await tabDragChecks(w, check: check, wait: wait)
            await tabPickChecks(w, check: check, wait: wait)
            await addressChecks(w, check: check, wait: wait)
            await openTabChecks(w, check: check, wait: wait)
            await mouseChecks(w, check: check, wait: wait)
            await thumbChecks(w, check: check, wait: wait)
            await confirmChecks(w, check: check, wait: wait)
            await columnChecks(w, check: check, wait: wait)
            await defaultViewChecks(w, check: check, wait: wait)
            await sidebarWidthChecks(w, check: check, wait: wait)
            await workspaceViewChecks(w, check: check, wait: wait)
            await panelChecks(w, check: check, wait: wait)
            // 기능 카드: 앞의 시험들에서 쓴 기능은 카드로 하지 않았어도 빠져 있다
            w.setSide(.tips, true)
            check("기능 카드: 평소에 쓴 기능은 권하지 않음 (남은 것 \(w.store.tips))", w.store.tips.isEmpty)
            w.setSide(.tips, false)
            await fullScreenChecks(w, check: check, wait: wait)

            try? FileManager.default.removeItem(atPath: configFolder)
            print(failed == 0 ? "모두 통과" : "실패 \(failed)개")
            exit(failed == 0 ? 0 : 1)
        }
    }
}

extension SelfTest {
    /// 새로 설치했을 때의 기본값 (session::mac_first_run, 2026-12-23 사용자 결정): 설정 파일이 없는 시험 폴더로 켠 첫 창을 본다.
    /// 뒤의 시험들은 레일, Pinned 먼저, 폴더 따라가기를 켠 모습에서 하나씩 바꿔 보므로, 본 뒤에 그렇게 맞춰 둔다
    static func firstRunChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let side = w.sidebar, titles = side.debugTitles
        check("처음 켬: 새 탭은 시작 화면, 숨김 항목·미리 보기 창 끔, 미리 보기 카드 켬", w.store.newTabPlace == PaneTab.startPath
              && !w.panes.showHidden && !w.panes.previewOpen && w.panes.cardOn && w.store.side(.card))
        check("처음 켬: 최근 위치, 폴더를 새 탭에서, 열려 있는 폴더는 그 탭으로 켬", w.store.side(.startRecent) && w.store.side(.newTab) && w.store.side(.reuseTab))
        check("처음 켬: 작업 공간은 회전판", w.spaceView == .carousel && side.debugHeader.wheel && !side.carousel.isHidden && w.rail.superview == nil)
        check("처음 켬: 사이드바는 즐겨찾기 먼저", w.store.side(.commonFirst) && titles.firstIndex(of: "이 Mac").map { at in
            titles.firstIndex(of: SidebarViewController.pinHint.title).map { at < $0 } == true } == true)
        check("처음 켬: 이 Mac은 접혀 있음 (지금 폴더까지 펼치지 않음)", !w.store.side(.treeFollow) && !side.treeFollow && !side.computerOpen && side.treeReads == 0)
        check("처음 켬: 사이드바 줄이 목록 너비를 채움 (안내 글이 잘리지 않고 이 Mac의 접기 표시가 오른쪽 끝에)", side.debugCellsFill)
        await tipChecks(w, check: check, wait: wait)
        w.setLook(.spaces, SpaceView.rail.rawValue)
        w.setSide(.commonFirst, false)
        w.setSide(.treeFollow, true)
    }

    /// 시작 화면의 기능 카드 (처음 켠 창에서 본다: 아직 아무 기능도 쓰지 않았다). 폴더는 임시 폴더만 연다.
    /// 찾기 카드는 누르지 않는다 (홈을 훑기 시작한다): 써 본 기록은 startChecks가 본다
    static func tipChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let p = w.panes.active, sv = p.startView
        let demo = makeDemoFolder("tips"), photos = demo + "/사진"
        let kept = (TipFolders.split, TipFolders.look, TipFolders.top)
        defer {
            (TipFolders.split, TipFolders.look, TipFolders.top) = kept
            try? FileManager.default.removeItem(atPath: demo)
        }
        FileManager.default.createFile(atPath: photos + "/바다.png", contents: Data("x".utf8))
        FileManager.default.createFile(atPath: photos + "/메모.txt", contents: Data("x".utf8))
        (TipFolders.split, TipFolders.look, TipFolders.top) = ([demo + "/문서", demo + "/업무"], [demo + "/없는 폴더", photos], [demo + "/문서"])
        func cards() -> [FeatureTip] { sv.items.compactMap(\.tip) }
        func until(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<60 {
                if ok() { return true }
                await wait(0.1)
            }
            return ok()
        }
        var looking: Bool { QLPreviewPanel.sharedPreviewPanelExists() && QLPreviewPanel.shared().isVisible }

        let first = cards()
        check("처음 켬: 시작 화면이 열리고 기능 카드가 권하는 차례대로 (\(first.count)장)", p.tab.isStart && !first.isEmpty && first == Array(FeatureTip.allCases.prefix(first.count)))
        check("기능 카드: 위쪽에 보이지만 차례는 맨 뒤 (첫 화살표는 늘 가던 곳에)", sv.items.first?.tip == nil && sv.items.last?.tip != nil
              && (sv.items.last?.rect.maxY ?? 0) < (sv.items.first?.rect.minY ?? 0))
        let last = (sv.accessibilityChildren() as? [NSAccessibilityElement])?.last
        check("기능 카드: 손쉬운 사용은 제목과 설명을 읽음, 우클릭 메뉴는 없음", last?.accessibilityLabel() == sv.items.last?.name && last?.accessibilityHelp() == sv.items.last?.desc
              && sv.menu(for: sv.items.count - 1) == nil)
        p.focus()
        sv.debugKey("down")
        sv.debugKey("up")
        check("기능 카드: ↑로 카드에 올라감", sv.items.indices.contains(sv.debugState.cursor) && sv.items[sv.debugState.cursor].tip != nil)

        // 열지 않고 크게 보기: 없는 폴더는 건너뛰고, 글보다 사진을 고른다. 닫으면 다음에 여는 법을 알린다
        w.runTip(.look)
        check("기능 카드: 크게 보기가 사진이 든 폴더를 열고 훑어보기를 띄움", await until { looking } && p.tab.path == photos && p.selectedItems.map(\.name) == ["바다.png"])
        check("기능 카드: 써 본 것은 빠짐", !w.store.tips.contains(.look))
        if looking { p.toggleQuickLook() }
        if await until({ !looking }) {
            check("기능 카드: 훑어보기를 닫으면 다시 여는 법을 알림", await until { p.toast.text.contains("Space") })
        } else {
            print("건너뜀  기능 카드: 훑어보기를 닫은 알림 (훑어보기 판이 닫히지 않음. 맥이 잠겼을 때)")
        }

        // 파일을 맨 위에 두기
        p.newTab(path: PaneTab.startPath)
        await wait(0.2)
        check("기능 카드: 빠진 자리에 다음 것이 들어옴", !cards().contains(.look) && cards() == Array(w.store.tips.prefix(cards().count)) && !cards().isEmpty)
        // 맨 아래의 빈 파일은 건너뛰고 그 위의 파일을 올린다
        FileManager.default.createFile(atPath: demo + "/문서/힣.txt", contents: nil)
        w.runTip(.top)
        check("기능 카드: 맨 위에 두기가 파일 하나를 고정하고 푸는 법을 알림", await until { p.topState == true } && p.tab.path == demo + "/문서"
              && p.selectedItems.map(\.name) != ["힣.txt"]
              && p.toast.text.contains("⌃⌘P") && !w.store.tips.contains(.top))
        w.toggleTop(nil)

        // 두 폴더 나란히 보기: 카드를 누른 것처럼
        p.newTab(path: PaneTab.startPath)
        await wait(0.2)
        if let i = sv.items.firstIndex(where: { $0.tip == .split }) { sv.open(i, newTab: false) }
        await wait(0.5)
        check("기능 카드: 나란히 보기가 화면을 나누고 두 폴더를 엶", w.panes.layout == .twoH && w.panes.panes.prefix(2).map(\.tab.path) == [demo + "/문서", demo + "/업무"]
              && w.panes.active.toast.text.contains("⌥⌘2") && !w.store.tips.contains(.split))
        w.panes.setLayout(.one)

        // 설정에서 끄면 카드가 없다. 뒤의 시작 화면 시험은 카드 없이 본다
        w.panes.active.newTab(path: PaneTab.startPath)
        await wait(0.2)
        let before = w.panes.active.startView.items.contains { $0.tip != nil }
        w.setSide(.tips, false)
        check("기능 카드: 설정에서 끄면 바로 없어짐", before && w.store.tips.isEmpty && !w.panes.active.startView.items.contains { $0.tip != nil })
        w.store.clearRecent()
    }
}

/// 확인용: 맥의 알림을 받았는지 적는다
private final class SelfTestFlag {
    var on = false
}

extension SelfTest {
    /// 전체 화면에서도 작업 막대가 눌리는지. 화면을 통째로 차지하므로 SAKADU_SELFTEST_FULLSCREEN=1일 때만 돈다 (자동 빌드)
    static func fullScreenChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        guard ProcessInfo.processInfo.environment["SAKADU_SELFTEST_FULLSCREEN"] == "1", let win = w.window else { return }
        let button = w.panes.workbar.hiddenButton
        /// 단추 자리를 누르면 맥이 마우스를 보낼 창. 맥이 도구 막대를 따로 된 창(NSToolbarFullScreenWindow)으로 띄우면 그 창이 받는다
        func receiver() -> String {
            let r = win.convertToScreen(button.convert(button.bounds, to: nil))
            let number = NSWindow.windowNumber(at: NSPoint(x: r.midX, y: r.midY), belowWindowWithWindowNumber: 0)
            return NSApp.window(withWindowNumber: number).map { String(describing: type(of: $0)) } ?? "다른 앱의 창"
        }
        func until(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<200 {
                if ok() { return true }
                await wait(0.1)
            }
            return ok()
        }
        /// 전체 화면을 켜거나 끄고, 맥이 다 바꿨다고 알릴 때까지 기다린다 (바뀌는 도중에 또 바꾸라고 하면 맥이 듣지 않는다)
        func toggle(until name: Notification.Name) async -> Bool {
            let done = SelfTestFlag()
            let seen = NotificationCenter.default.addObserver(forName: name, object: win, queue: nil) { _ in MainActor.assumeIsolated { done.on = true } }
            defer { NotificationCenter.default.removeObserver(seen) }
            win.toggleFullScreen(nil)
            let ok = await until { done.on }
            await wait(1)
            return ok
        }
        let entered = await toggle(until: NSWindow.didEnterFullScreenNotification)
        // 막 들어갔을 때는 맥이 그 창을 잠시 띄우기도 한다: 물러나는지 본다
        let clear = await until { !receiver().contains("Toolbar") }
        check("전체 화면: 작업 막대를 누르면 도구 막대 창이 가로채지 않음 (받는 창 \(receiver()))", entered && clear)
        let left = await toggle(until: NSWindow.didExitFullScreenNotification)
        let mid = win.standardWindowButton(.closeButton).map { win.frame.height - $0.convert($0.bounds, to: nil).midY } ?? 0
        check("전체 화면: 나오면 신호등 단추가 다시 막대 높이의 가운데 (\(mid))", left && abs(mid - Tok.bar / 2) < 1.5)
    }

    static func linkChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let root = makeDemoFolder("link"), p = w.panes.active
        let fm = FileManager.default
        let members = [root + "/문서", root + "/사진"]
        p.newTab(path: root)
        defer { p.closeTab(); try? fm.removeItem(atPath: root) }
        for _ in 0..<60 where p.tab.loading { await wait(0.05) }
        // 우클릭 'Link' 하위 메뉴 (Windows #145와 같은 줄)
        func linkTitles(row: Int?) -> [String] {
            (p.contextMenu(row: row)?.item(withTitle: "링크")?.submenu?.items ?? []).map { $0.isSeparatorItem ? "-" : ($0.state == .on ? "[v] " : "") + $0.title + ($0.isEnabled ? "" : " (off)") }
        }
        func pickLink(row: Int?, _ title: String) {
            guard let item = p.contextMenu(row: row)?.item(withTitle: "링크")?.submenu?.item(withTitle: title),
                  let action = item.action else { return }
            NSApp.sendAction(action, to: item.target, from: item)
        }
        if let l = p.tab.listing, let a = l.index(of: "문서"), let b = l.index(of: "사진") {
            p.select(rows: [a, b])
            check("링크 메뉴: 폴더 둘에서 연결하기·표시", linkTitles(row: a) == ["고른 폴더 연결하기", "연결할 폴더로 표시"])
            p.select(rows: [a])
            check("링크 메뉴: 폴더 하나에서 관리·표시", linkTitles(row: a) == ["링크 관리…", "-", "연결할 폴더로 표시"])
            check("링크 메뉴: 빈 곳이면 이 폴더가 대상", linkTitles(row: nil) == ["링크 관리…", "-", "연결할 폴더로 표시"])
            p.select(rows: [a])
            pickLink(row: a, "연결할 폴더로 표시")
            for _ in 0..<60 where p.toast.text != "연결할 폴더로 표시했어요 (1개)" { await wait(0.05) }
            check("링크 메뉴: 표시하면 알림", p.toast.text == "연결할 폴더로 표시했어요 (1개)")
            check("링크 메뉴: 표시한 폴더는 풀기", linkTitles(row: a) == ["링크 관리…", "-", "연결할 폴더 표시 풀기"])
            check("링크 메뉴: 다른 폴더에서 이어 만들기", linkTitles(row: b) == ["링크 관리…", "-", "연결할 폴더로 표시", "표시한 폴더 1개와 연결하기"])
            pickLink(row: a, "연결할 폴더 표시 풀기")
            for _ in 0..<60 where p.toast.text != "연결할 폴더 표시를 풀었어요" { await wait(0.05) }
            check("링크 메뉴: 표시 풀기", p.toast.text == "연결할 폴더 표시를 풀었어요" && linkTitles(row: a).last == "연결할 폴더로 표시")
        } else { check("링크: 시험 폴더를 읽음", false) }
        // 표시한 폴더와 이어 만들면 표시가 풀린다
        _ = FolderLink.mark([members[0]], on: true)
        guard case .success(let path) = FolderLink.create(name: "함께", parent: root, members: [members[1]], marked: true),
              let link = FolderLink.list(member: members[0]).first else {
            check("링크: 새 공유 폴더 만들기", false)
            return
        }
        check("링크: 표시한 폴더와 이어 만들고 표시를 풂", link.members.count == 2
              && FolderLink.menuLines(targets: [members[0]], siblings: false).first?.kind == .mark)
        // 있는 Link에 더하기: 이미 묶였으면 체크, 아니면 더하고 연결된 폴더가 늘어난다
        let extra = root + "/음악"
        try? fm.createDirectory(atPath: extra, withIntermediateDirectories: false)
        let joinedLine = FolderLink.menuLines(targets: [members[0]], siblings: false).last
        let addLine = FolderLink.menuLines(targets: [extra], siblings: false).last
        check("링크 메뉴: 있는 링크 줄 (연결됐으면 체크)", joinedLine?.checked == true && joinedLine?.label == "‘함께’에 더하기"
              && addLine?.kind == .add && addLine?.checked == false && addLine?.enabled == true)
        if let id = addLine?.id, case .success(let note) = FolderLink.add(id: id, targets: [extra]) {
            check("링크 메뉴: 있는 링크에 더하기", note == "‘함께’에 연결했어요" && FolderLink.list(member: extra).first?.members.count == 3)
        } else { check("링크 메뉴: 있는 링크에 더하기", false) }
        check("링크 메뉴: 링크 폴더 자체에는 더할 수 없음", FolderLink.menuLines(targets: [path], siblings: false).last?.enabled == false)

        // 설정 › Link (Windows 설정 › Link): Link마다 카드, 구성 폴더 빼기, 전 기록으로 되돌리기, 이름 바꾸기, 표시 모두 풀기
        let model = SettingsModel(indexAtStartup: false, save: { _ in true }, onChange: { _ in },
                                  places: SearchPlaces(icloud: { false }, setICloud: { _ in true }, folders: { [] }, add: { _ in true }, remove: { _ in true }, pick: { [] }),
                                  onPlaces: {}, side: w.sideDesk)
        model.refreshLinks()
        for _ in 0..<60 where model.links.count != 1 { await wait(0.05) }
        check("설정 › 링크: 링크 카드와 구성 폴더", model.links.first?.id == link.id && model.links.first?.members.count == 3 && model.linkZones)
        if let card = model.links.first, let last = card.members.last {
            await model.removeLinkMember(card, last)
            for _ in 0..<60 where model.links.first?.members.count != 2 { await wait(0.05) }
            check("설정 › 링크: 구성 폴더 빼기", model.links.first?.members.count == 2 && model.linkNote?.text.hasPrefix("뺐어요: ") == true && model.linkHasPrev)
            await model.undoLinks()
            for _ in 0..<60 where model.links.first?.members.count != 3 { await wait(0.05) }
            check("설정 › 링크: 전 기록으로 되돌리기", model.links.first?.members.count == 3 && model.linkNote?.text == "전 기록으로 되돌렸어요")
            await model.renameLink(card, to: "같이")
            for _ in 0..<60 where model.links.first?.name != "같이" { await wait(0.05) }
            check("설정 › 링크: 이름 바꾸기 (폴더 이름은 그대로)", model.links.first?.name == "같이" && model.links.first?.path == path && fm.fileExists(atPath: path))
            // 사카두 밖에서 Link 폴더를 옮기면 찾을 수 없음 → 옮긴 곳을 다시 고르면 이어진다 (Windows '다시 고르기…')
            let away = root + "/옮긴 링크"
            if (try? fm.moveItem(atPath: path, toPath: away)) != nil {
                model.refreshLinks()
                for _ in 0..<60 where model.links.first?.available != false { await wait(0.05) }
                check("설정 › 링크: 밖에서 옮기면 찾을 수 없음", model.links.first?.available == false)
                if let gone = model.links.first {
                    await model.relocateLink(gone, to: away)
                    for _ in 0..<60 where model.links.first?.available != true { await wait(0.05) }
                    check("설정 › 링크: 옮긴 곳을 고르면 다시 이어짐", model.links.first?.path.hasSuffix("/옮긴 링크") == true && model.links.first?.available == true
                          && model.linkNote?.text.hasPrefix("다시 이었어요: ") == true)
                }
                // 다음 시험을 위해 제자리로 (같은 폴더라 파일 번호가 같아 처음 id로 돌아온다).
                // FileManager는 한글 이름을 풀어 쓴 꼴(NFD)로 적어 Rust의 기록(NFC)과 글자가 달라진다: rename(2)로 그대로 옮긴다.
                // Swift의 ==는 두 꼴을 같게 보므로 id는 바이트로 견준다
                let back = Darwin.rename(away, path) == 0
                if let moved = FolderLink.list(member: nil).first { _ = moved.relocate(to: path) }
                check("설정 › 링크: 제자리로 다시 이음", back && FolderLink.list(member: nil).first.map { $0.id.utf8.elementsEqual(link.id.utf8) && $0.available } == true)
            } else { check("설정 › 링크: 시험용으로 링크 폴더 옮기기", false) }
        } else { check("설정 › 링크: 구성 폴더 빼기", false) }
        _ = FolderLink.mark([root + "/업무"], on: true)
        model.refreshLinks()
        for _ in 0..<60 where model.linkMarks.count != 1 { await wait(0.05) }
        check("설정 › 링크: 표시한 폴더가 폴더 판에 골라진 채로 보임", model.linkMarks.count == 1 && model.linkMarks.allSatisfy(model.linkTray.contains))
        if let marked = model.linkMarks.first { await model.pickLinkFolder(marked) }
        for _ in 0..<60 where !model.linkMarks.isEmpty { await wait(0.05) }
        check("설정 › 링크: 한 번 더 누르면 풀림", model.linkMarks.isEmpty && FolderLink.marks().isEmpty)
        let shared = path + "/공유.txt"
        fm.createFile(atPath: shared, contents: Data("shared".utf8))
        check("링크: 어느 쪽에서도 같은 폴더", link.valid() && FolderLink.list(member: members[1]).first?.id == link.id)
        p.go(members[0])
        for _ in 0..<60 where p.tab.loading || p.linkShelf.count != 1 { await wait(0.05) }
        check("링크: 칸 아래에 공유 파일이 보임", p.linkShelf.current?.id == link.id && p.linkShelf.count == 1)
        check("링크: 일반 목록과 선택을 분리", p.tab.listing?.index(of: "공유.txt") == nil)
        // 머리글: 아이콘(폴더 셋이면 갈래)과 이름, 개수. 이름을 누르면 그 자리에서 고치고 바로 보인다
        let shelf = p.linkShelf
        check("링크 머리글: 아이콘과 이름만, 셋이면 갈래 아이콘", shelf.debugHead == ["link-many", "같이", "1"])
        check("링크 머리글: 메뉴", shelf.debugHeadMenu?.items.map { $0.isSeparatorItem ? "-" : $0.title } == ["열기", "새 탭에서 열기", "-", "새 폴더", "이름 바꾸기", "-", "링크 설정"])
        shelf.debugPressName()
        let naming = shelf.debugNaming
        shelf.debugName("봄 행사")
        for _ in 0..<60 where shelf.debugHead[1] != "봄 행사" { await wait(0.05) }
        check("링크 머리글: 이름을 누르면 그 자리에서 고치고 새로 고침 없이 보임", naming == "같이" && shelf.debugHead[1] == "봄 행사" && shelf.debugNaming == nil && fm.fileExists(atPath: path))
        shelf.debugPressName()
        shelf.debugName("같이")
        for _ in 0..<60 where shelf.debugHead[1] != "같이" { await wait(0.05) }
        // 링크 구역의 '새 폴더'는 연 폴더가 아니라 링크 폴더 안에 생기고, 그 줄에서 이름을 고친다
        if let item = shelf.debugHeadMenu?.item(withTitle: "새 폴더"), let action = item.action { NSApp.sendAction(action, to: item.target, from: item) }
        for _ in 0..<60 where shelf.debugEditing == nil { await wait(0.05) }
        let made = shelf.debugEditing ?? ""
        check("링크 구역: 새 폴더는 링크 폴더 안에 (\(made))", !made.isEmpty && fm.fileExists(atPath: path + "/" + made) && !fm.fileExists(atPath: members[0] + "/" + made))
        shelf.debugRename("안쪽")
        for _ in 0..<60 where !shelf.debugLines.contains("안쪽") { await wait(0.05) }
        check("링크 구역: 새 폴더의 이름을 그 줄에서 고침", shelf.debugLines.contains("안쪽") && fm.fileExists(atPath: path + "/안쪽"))
        // 링크 폴더를 열면 링크 파일을 그 안의 폴더로 끌 때 옮긴다 (복사가 아니다)
        check("링크 폴더: 링크 파일을 안의 폴더에 놓으면 옮기기", p.dropOperation(paths: [shared], copyOnly: false, to: path + "/안쪽") == .move)
        try? fm.removeItem(atPath: path + "/안쪽")
        for _ in 0..<60 where p.linkShelf.count != 1 { await wait(0.05) }

        // Link 함께 보기 (Windows #168): 보기 메뉴의 체크 줄. 끄면 구역이 사라지고 세션에 linkzones=0, 켜면 다시 보인다
        let zonesItem = NSApp.mainMenu?.items.first { $0.title == "보기" }?.submenu?.items.first { $0.action == #selector(MainWindowController.toggleLinkZones(_:)) }
        func sessionText() -> String { (try? String(contentsOfFile: SelfTest.configFolder + "/session.txt", encoding: .utf8)) ?? "" }
        NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
        for _ in 0..<60 where !w.hasLinks { await wait(0.05) }
        check("링크 함께 보기: 보기 메뉴에 켜진 채, 링크가 있으면 누를 수 있음",
              zonesItem?.title == "링크 함께 보기" && zonesItem.map { w.validateMenuItem($0) && $0.state == .on } == true)
        w.toggleLinkZones(nil)
        for _ in 0..<60 where !p.linkShelf.isHidden { await wait(0.05) }
        check("링크 함께 보기: 끄면 구역이 사라지고 알림, 세션에 적힘", p.linkShelf.isHidden && p.linkShelf.current == nil
              && p.toast.text == "링크를 숨겼어요 · 보기 메뉴에서 다시 켜요" && sessionText().contains("linkzones=0\n")
              && zonesItem.map { w.validateMenuItem($0) && $0.state == .off } == true)
        p.reload()
        await wait(0.3)
        check("링크 함께 보기: 꺼 두면 다시 읽어도 구역이 없음", p.linkShelf.isHidden)
        let again = MainWindowController(persists: false)
        check("링크 함께 보기: 다시 켜도 꺼진 채", !again.store.side(.linkZones) && !again.panes.linkZones)
        again.window?.close()
        w.toggleLinkZones(nil)
        for _ in 0..<60 where p.linkShelf.count != 1 { await wait(0.05) }
        check("링크 함께 보기: 켜면 다시 보이고 세션에 적힘", p.linkShelf.current?.id == link.id && p.linkShelf.count == 1
              && p.toast.text == "링크를 다시 보여요" && sessionText().contains("linkzones=1\n"))

        await linkScopeChecks(w, root: root, check: check, wait: wait)
        await linkPlaceChecks(w, root: root, check: check, wait: wait)
        p.go(members[0])
        for _ in 0..<60 where p.tab.loading || p.linkShelf.count == 0 { await wait(0.05) }

        guard case .success = link.remove() else { check("링크: 연결 끊기", false); return }
        NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
        for _ in 0..<60 where !p.linkShelf.isHidden { await wait(0.05) }
        check("링크: 연결만 끊고 실제 파일은 남김", p.linkShelf.isHidden && !link.valid() && fm.fileExists(atPath: shared))
        for _ in 0..<60 where w.hasLinks { await wait(0.05) }
        check("링크 함께 보기: 링크가 없으면 흐림", zonesItem.map { !w.validateMenuItem($0) } == true)
        check("사이드바 링크: 링크가 없으면 구역도 없음", w.sidebar.debugLinks.isEmpty)
    }

    /// 파일마다 함께 볼 폴더 (#168): 폴더 셋(문서·사진·음악)을 묶은 Link에서 좁히고, 되돌리고, Link에 넣은 뒤 알림의 '범위 바꾸기'
    private static func linkScopeChecks(_ w: MainWindowController, root: String, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let p = w.panes.active, fm = FileManager.default
        func settle(_ done: () -> Bool) async -> Bool {
            for _ in 0..<80 where !done() { await wait(0.05) }
            return done()
        }
        /// 그렇게 될 때까지 기다려 확인한다. 안 되면 지금 모습(now)을 함께 적는다
        func expect(_ name: String, _ now: () -> Any, _ done: () -> Bool) async {
            let ok = await settle(done)
            check(ok ? name : name + " (지금: \(now()))", ok)
        }
        guard let link = p.linkShelf.current, let here = link.here, link.members.count == 3,
              let other = link.members.first(where: { $0.hasSuffix("/사진") }), let third = link.members.first(where: { $0.hasSuffix("/음악") }) else {
            check("함께 볼 폴더: 폴더 셋을 연결한 링크", false)
            return
        }
        let file = link.path + "/공유.txt"
        let menu = FolderLink.scopeMenu(paths: [file], here: here)
        let shown = p.linkShelf.debugMenu("공유.txt")?.item(withTitle: "함께 볼 폴더")?.submenu?.items ?? []
        check("함께 볼 폴더: 우클릭 메뉴 (모두에 체크, 다른 폴더마다 한 줄)", shown.map(\.title) == menu?.lines.map(\.label) && shown.count == 3
              && shown.first?.state == .on && shown.contains { $0.title == "사진과만" } && shown.contains { $0.title == "음악과만" })
        p.setScope(id: link.id, paths: [file], dirs: link.members.filter { $0 == here || $0 == other }, here: here)
        await expect("함께 볼 폴더: 좁히면 이름표가 붙고 진짜 하위 폴더로 옮겨짐", { (p.linkShelf.debugLines, p.toast.text) }) {
            p.linkShelf.debugLines == ["공유.txt [사진과]"] && !fm.fileExists(atPath: file)
        }
        p.go(third)
        check("함께 볼 폴더: 고르지 않은 폴더에서는 보이지 않음", await settle { !p.tab.loading && p.linkShelf.current?.here == third && p.linkShelf.current?.id == link.id && p.linkShelf.count == 0 })
        p.go(other)
        await expect("함께 볼 폴더: 고른 폴더에서는 그쪽에서 본 이름표로 보임", { p.linkShelf.debugLines }) { p.linkShelf.debugLines == ["공유.txt [문서와]"] }
        // 밖에서 범위 폴더에 넣은 파일: 처음 읽자마자 넣어도 놓치지 않는다
        if let scope = p.linkShelf.watchDirs.first(where: { $0 != link.path }) {
            let outside = scope + "/밖에서.txt"
            fm.createFile(atPath: outside, contents: Data("out".utf8))
            await expect("함께 볼 폴더: 밖에서 그 자리에 넣은 파일도 보임", { p.linkShelf.debugLines }) { p.linkShelf.debugLines.contains("밖에서.txt [문서와]") }
            try? fm.removeItem(atPath: outside)
            await expect("함께 볼 폴더: 밖에서 지우면 사라짐", { p.linkShelf.debugLines }) { p.linkShelf.debugLines == ["공유.txt [문서와]"] }
        } else { check("함께 볼 폴더: 밖에서 그 자리에 넣은 파일도 보임", false) }
        p.undoFileOp()
        await expect("함께 볼 폴더: 실행 취소하면 다시 모두가 봄", { (p.linkShelf.debugLines, p.toast.text) }) { p.linkShelf.debugLines == ["공유.txt"] && fm.fileExists(atPath: file) }
        // 고르는 창: 지금 폴더는 줄이 없고, 하나는 더 골라야 누를 수 있다
        if let menu {
            let sheet = ScopeSheet(menu)
            let before = sheet.alert.buttons.first?.isEnabled
            sheet.boxes.first?.button.performClick(nil)
            check("함께 볼 폴더: 여럿 고르기 창", sheet.boxes.count == 2 && before == false && sheet.alert.buttons.first?.isEnabled == true && sheet.dirs.count == 2)
        } else { check("함께 볼 폴더: 여럿 고르기 창", false) }
        // Link에 넣으면 모두 함께 보고, 알림에서 바로 좁힐 수 있다
        let fresh = root + "/새 글.txt"
        fm.createFile(atPath: fresh, contents: Data("new".utf8))
        p.linkShelf.debugDrop([fresh], on: nil)
        await expect("함께 볼 폴더: 링크에 넣은 뒤 알림의 '범위 바꾸기'", { (p.toast.text, p.toast.debugAction ?? "단추 없음") }) {
            p.toast.debugAction == "범위 바꾸기" && p.toast.text.hasSuffix("모두 함께 봐요") && fm.fileExists(atPath: fresh)
        }
        check("함께 볼 폴더: 넣은 파일이 구역에 보임", await settle { p.linkShelf.count == 2 })
        // 고른 것은 목록과 구역 가운데 한쪽에만: 구역에서 고른 채 ⌘⌫를 눌러도 목록의 파일은 그대로다
        p.go(here)
        await expect("링크 구역: 연결된 폴더로 돌아옴", { (p.tab.path, p.linkShelf.count) }) {
            !p.tab.loading && p.tab.path == here && p.linkShelf.current?.here == here && p.linkShelf.count == 2 && (p.tab.listing?.count ?? 0) > 0
        }
        for stop in [ViewStop.list, .iconM] {
            p.setStop(stop)
            p.selectFirstRows(1)
            let kept = p.selectedItems.map(\.path)
            p.linkShelf.debugSelect(2)
            let moved = p.selectedItems.isEmpty && p.linkShelf.debugSelected == 2
            w.moveToTrash(nil)
            await wait(0.2)
            let safe = kept.count == 1 && kept.allSatisfy { fm.fileExists(atPath: $0) }
            p.selectFirstRows(1)
            check("링크 구역: 고른 것은 목록과 구역 가운데 한쪽에만 (\(stop))", moved && safe && p.linkShelf.debugSelected == 0 && p.selectedItems.count == 1)
        }
        p.select(rows: [])
        p.setStop(.list)
        // 두 칸: 지금 칸이 아닌 칸의 구역을 누르거나 고르면 그 칸이 지금 칸이 된다 (⌘⌫가 옆 칸에서 고른 파일을 지우지 않게)
        func layout(_ l: PaneLayout) {
            let item = NSMenuItem()
            item.tag = l.rawValue
            w.setLayout(item)
        }
        layout(.twoH)
        let side = w.panes.panes[1], was = side.tab.path
        side.go(here)
        await expect("링크 구역: 두 칸이면 옆 칸에도 보임", { (side.tab.path, side.linkShelf.count) }) { !side.tab.loading && side.tab.path == here && side.linkShelf.count == 2 }
        w.panes.paneDidActivate(p)
        p.selectFirstRows(1)
        let kept = p.selectedItems.map(\.path)
        let focused = side.linkShelf.debugFocus()
        check("링크 구역: 옆 칸의 구역을 누르면 그 칸이 지금 칸", focused && w.panes.active === side && side.view.window?.firstResponder !== side.debugListView)
        w.panes.paneDidActivate(p)
        side.linkShelf.debugSelect(1)
        let picked = w.panes.active === side && side.linkShelf.debugSelected == 1
        w.moveToTrash(nil)
        await wait(0.2)
        check("링크 구역: 옆 칸의 구역에서 고르고 지워도 앞 칸에서 고른 파일은 그대로", picked && kept.count == 1 && kept.allSatisfy { fm.fileExists(atPath: $0) } && p.selectedItems.map(\.path) == kept)
        side.go(was)
        w.panes.paneDidActivate(p)
        layout(.one)
        p.select(rows: [])
        check("링크 구역: 한 칸으로 돌아옴", w.panes.active === p)
    }

    /// Link 폴더에서 한 목록으로 보기, 사이드바의 Link, 새 Link 만들기 판 (#168)
    private static func linkPlaceChecks(_ w: MainWindowController, root: String, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let p = w.panes.active, fm = FileManager.default, side = w.sidebar
        func settle(_ done: () -> Bool) async -> Bool {
            for _ in 0..<80 where !done() { await wait(0.05) }
            return done()
        }
        /// 그렇게 될 때까지 기다려 확인한다. 안 되면 지금 모습(now)을 함께 적는다
        func expect(_ name: String, _ now: () -> Any, _ done: () -> Bool) async {
            let ok = await settle(done)
            check(ok ? name : name + " (지금: \(now()))", ok)
        }
        func titles(_ menu: NSMenu?) -> [String] { menu?.items.map { $0.isSeparatorItem ? "-" : $0.title } ?? [] }
        func sessionText() -> String { (try? String(contentsOfFile: SelfTest.configFolder + "/session.txt", encoding: .utf8)) ?? "" }
        guard let link = FolderLink.list(member: nil).first, let empty = link.members.first(where: { $0.hasSuffix("/음악") }) else {
            check("링크 폴더: 연결된 폴더까지 한 목록", false)
            return
        }

        // 한 목록 (E): Link 폴더를 열면 연결된 폴더마다 머리글과 그 폴더의 파일
        p.go(link.path)
        let shelf = p.linkShelf
        let ready = await settle { !p.tab.loading && shelf.hub?.id == link.id && shelf.debugLines.contains("▾ 음악") && shelf.debugLines.contains("회의록.md") && shelf.debugLines.contains("제주") }
        let all = shelf.debugLines
        check("링크 폴더: 연결된 폴더마다 머리글과 파일 (\(all))", ready && ["▾ 문서", "▾ 사진", "▾ 음악"].allSatisfy(all.contains) && all.count == 6)
        check("링크 폴더: 함께 보는 파일은 위의 목록에 그대로", p.tab.listing?.index(of: "공유.txt") != nil && shelf.current == nil && !shelf.isHidden)
        check("링크 폴더: 머리글 메뉴", titles(shelf.debugMenu("▾ 문서")) == ["열기", "새 탭에서 열기", "-", "새 폴더", "접기"])
        // 링크 폴더를 열었으면 구역 머리의 '새 폴더'는 위의 목록에 생긴다: 이름도 거기서 고친다
        if let item = shelf.debugHeadMenu?.item(withTitle: "새 폴더"), let action = item.action { NSApp.sendAction(action, to: item.target, from: item) }
        await expect("링크 폴더: 구역 머리의 새 폴더는 위의 목록에서 이름을 고침", { (p.renaming?.item.name ?? "-", p.tab.listing?.count ?? -1) }) { p.renaming?.item.name == "새 폴더" }
        p.renaming?.end(nil)
        try? fm.removeItem(atPath: link.path + "/새 폴더")
        p.reload()
        _ = await settle { !p.tab.loading && p.tab.listing?.index(of: "새 폴더") == nil }
        shelf.debugPress("▾ 문서")
        check("링크 폴더: 머리글을 누르면 접힘", shelf.debugLines.count == all.count - 2 && shelf.debugLines.contains("▸ 문서") && !shelf.debugLines.contains("회의록.md"))
        shelf.debugPress("▸ 문서")
        check("링크 폴더: 다시 누르면 펼침", await settle { shelf.debugLines == all })
        let only = root + "/혼자.txt"
        fm.createFile(atPath: only, contents: Data("only".utf8))
        shelf.debugDrop([only], on: "음악")
        await expect("링크 폴더: 연결된 폴더의 구역에 놓으면 그 폴더에만", { p.toast.text }) {
            p.toast.text == "‘음악’ 폴더에만 넣었어요" && fm.fileExists(atPath: empty + "/혼자.txt") && !fm.fileExists(atPath: link.path + "/혼자.txt")
        }
        await expect("링크 폴더: 넣은 파일이 그 구역에 보임", { shelf.debugLines }) { shelf.debugLines.contains("혼자.txt") }
        // 구역에서 고른 채 붙여 넣으면 그 폴더에만. 다시 읽은 뒤에도 고른 채라 거듭 붙여 넣어도 같다
        if let docs = link.members.first(where: { $0.hasSuffix("/문서") }) {
            func pasted(_ dir: String) -> [String] { ((try? fm.contentsOfDirectory(atPath: dir)) ?? []).filter { $0.hasPrefix("혼자") } }
            FileClipboard.write([URL(fileURLWithPath: only)])
            shelf.debugPick("회의록.md")
            let holds = shelf.debugSelected == 1
            p.paste(nil)
            await expect("링크 폴더: 구역에서 고른 채 붙여 넣으면 그 폴더에만", { (holds, p.toast.text, pasted(docs), pasted(link.path)) }) {
                holds && p.toast.text == "‘문서’ 폴더에만 넣었어요" && pasted(docs).count == 1 && pasted(link.path).isEmpty && shelf.debugLines.filter { $0.hasPrefix("혼자") }.count == 2
            }
            let still = shelf.debugSelected == 1
            p.paste(nil)
            await expect("링크 폴더: 거듭 붙여 넣어도 같은 폴더로", { (still, pasted(docs), pasted(link.path)) }) { still && pasted(docs).count == 2 && pasted(link.path).isEmpty }
            p.focus()
            check("링크 폴더: 목록을 누르면 구역에서 고른 것이 풀림", shelf.debugSelected == 0)
            for f in pasted(docs) { try? fm.removeItem(atPath: docs + "/" + f) }
            _ = await settle { shelf.debugLines.filter { $0.hasPrefix("혼자") }.count == 1 }
        } else { check("링크 폴더: 구역에서 고른 채 붙여 넣으면 그 폴더에만", false) }
        // 다른 서버에 있는 연결된 폴더는 누를 때만 읽는다
        shelf.debugRemote = [empty]
        p.go(root)
        _ = await settle { !p.tab.loading && p.tab.path == root }
        p.go(link.path)
        let far = "▸ 음악 (다른 서버에 있어요 · 눌러서 열기)"
        await expect("링크 폴더: 다른 서버의 폴더는 저절로 읽지도 지켜보지도 않음", { (shelf.debugLines, shelf.watchDirs) }) {
            shelf.debugLines.contains(far) && shelf.debugLines.contains("회의록.md") && !shelf.debugLines.contains("혼자.txt") && shelf.watchDirs.count == 2 && !shelf.watchDirs.contains(empty)
        }
        shelf.debugPress(far)
        await expect("링크 폴더: 누르면 읽음", { shelf.debugLines }) { shelf.debugLines.contains("▾ 음악") && shelf.debugLines.contains("혼자.txt") && shelf.watchDirs.contains(empty) }
        p.refreshLinks(force: true)
        await wait(0.3)
        check("링크 폴더: 누른 뒤에는 다시 읽어도 펼친 채", shelf.debugLines.contains("▾ 음악") && shelf.debugLines.contains("혼자.txt"))
        shelf.debugRemote = nil

        // 사이드바 (D)
        await expect("사이드바 링크: 머리글과 링크마다 한 줄, 연 링크는 지금 위치로", { side.debugLinks }) { side.debugLinks == ["링크", "같이"] && side.debugIsCurrent(path: link.path) }
        check("사이드바 링크: 머리글 메뉴", titles(side.debugLinkMenu(nil)) == ["새 링크…", "-", "접기", "링크 설정"])
        check("사이드바 링크: 줄 메뉴", titles(side.debugLinkMenu("같이")) == ["열기", "새 탭에서 열기", "-", "이름 바꾸기", "링크 설정"])
        side.debugClickLink(nil)
        check("사이드바 링크: 머리글을 누르면 접히고 세션에 적힘", side.debugLinks == ["링크"] && sessionText().contains("fold=links\n"))
        side.debugClickLink(nil)
        check("사이드바 링크: 다시 누르면 펼침", side.debugLinks == ["링크", "같이"] && !sessionText().contains("fold="))
        p.go(root)
        _ = await settle { !p.tab.loading && p.tab.path == root }
        let tabs = p.tabs.count
        side.debugClickLink("같이")
        check("사이드바 링크: 누르면 링크 폴더를 엶", await settle { p.tab.path == link.path })
        if p.tabs.count > tabs { p.closeTab() }
        _ = side.debugPick("이름 바꾸기", in: side.debugLinkMenu("같이"))
        let editing = side.isRenamingRow
        side.debugCommitRowRename("우리")
        check("사이드바 링크: 그 자리에서 이름 바꾸기 (폴더 이름은 그대로)", await settle { side.debugLinks == ["링크", "우리"] } && editing && fm.fileExists(atPath: link.path))
        p.go(root)
        _ = await settle { !p.tab.loading && p.tab.path == root }
        let moved = root + "/옮길 것.txt"
        fm.createFile(atPath: moved, contents: Data("move".utf8))
        let took = side.debugLinkRow("우리").map { side.debugDrop([moved], row: $0) } ?? false
        let landed = await settle { fm.fileExists(atPath: link.path + "/옮길 것.txt") }
        check("사이드바 링크: 줄에 놓으면 링크 폴더로", took && landed)

        // 설정 › 링크의 그림판
        guard let app = NSApp.delegate as? AppDelegate else { check("링크 그림판", false); return }
        app.settings.forget()
        check("사이드바 링크: 머리글의 +에 그림이 있음", side.debugAddButton?.image != nil)
        side.debugAddLink()
        check("링크 그림판: 사이드바의 +로 설정 › 링크가 열림", app.settings.isVisible && app.settings.model?.page == .links)
        guard let model = app.settings.model else { return }
        // 모아 두는 폴더(홈의 LINK)는 시험 폴더 안으로 바꿔 둔다
        let home = FolderLink.home
        FolderLink.home = root + "/LINK"
        defer { FolderLink.home = home }
        let picked = ["가", "나"].map { root + "/" + $0 }, before = root + "/업무"
        for dir in picked { try? fm.createDirectory(atPath: dir, withIntermediateDirectories: false) }
        _ = FolderLink.mark([before], on: true)
        p.reload()
        _ = await settle { p.tab.listing?.index(of: "가") != nil && p.tab.listing?.index(of: "나") != nil }
        if let l = p.tab.listing, let a = l.index(of: "가"), let b = l.index(of: "나") {
            p.select(rows: [a, b])
            if let item = p.contextMenu(row: a)?.item(withTitle: "링크")?.submenu?.item(withTitle: "고른 폴더 연결하기"), let action = item.action {
                NSApp.sendAction(action, to: item.target, from: item)
            }
        }
        // 고른 폴더는 설정을 거치지 않고 바로 연결되고, 이름을 바로 적을 수 있다. 전에 표시해 둔 폴더는 섞이지 않는다
        func atOnce() -> FolderLink? { FolderLink.list(member: nil).first { $0.path == root + "/LINK/01" } }
        await expect("바로 연결: 고른 폴더 둘이 모아 두는 폴더의 01로", { (p.toast.text, FolderLink.list(member: nil).map(\.path)) }) { atOnce()?.members.count == 2 && p.toast.text == "폴더 2개를 연결했어요" }
        check("바로 연결: 전에 표시해 둔 폴더는 그대로", FolderLink.marks().count == 1)
        await expect("바로 연결: 사이드바의 새 줄에서 이름을 바로 고침", { side.debugLinks }) { side.isRenamingRow }
        side.debugCommitRowRename("가을")
        await expect("바로 연결: 번호 폴더는 링크 이름으로 보임", { Fmt.linkNames }) { Fmt.displayName(root + "/LINK/01") == "가을" }
        p.go(picked[0])
        await expect("바로 연결: 폴더 둘이면 사슬 아이콘", { p.linkShelf.debugHead }) { !p.tab.loading && p.linkShelf.debugHead == ["link", "가을", "0"] }
        p.go(root)
        _ = await settle { !p.tab.loading && p.tab.path == root }
        if let one = atOnce() { _ = one.remove() }
        FolderLink.clearMarks()
        await linkBoardChecks(app, root: root, dirs: picked + [before], check: check)
        await expect("사이드바 링크: 새로 만든 링크도 보임", { side.debugLinks }) { side.debugLinks.contains("봄") }
        FolderLink.clearMarks()
        for made in FolderLink.list(member: nil) where made.id != link.id { _ = made.remove() }
        NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
        _ = await settle { side.debugLinks == ["링크", "우리"] }
        app.settings.close()
        app.settings.forget()
    }

    /// 설정 › 링크의 그림판: 자리, 끌어서 잇기, 골라서 잇기, 그 자리에서 이름 고치기. dirs는 아직 잇지 않은 폴더 셋
    static func linkBoardChecks(_ app: AppDelegate, root: String, dirs: [String], check: (String, Bool) -> Void) async {
        /// 끝난 모습이 될 때까지 기다린다 (느린 러너는 더 오래)
        func expect(_ name: String, _ now: () -> Any, _ done: () -> Bool) async {
            var ok = done()
            for _ in 0..<200 where !ok {
                try? await Task.sleep(for: .milliseconds(50))
                ok = done()
            }
            check(ok ? name : name + " (지금: \(now()))", ok)
        }
        // 자리: 둘은 단추 양쪽에, 셋 이상은 가지로. 어느 것도 겹치거나 폭을 넘지 않는다
        func apart(_ p: LinkPicture) -> Bool {
            let all = p.tiles + [p.add] + (p.hub.isEmpty ? [] : [p.hub])
            return all.allSatisfy { $0.minX >= 14 && $0.maxX <= 406 }
                && all.indices.allSatisfy { i in all[(i + 1)...].allSatisfy { !$0.intersects(all[i]) } }
        }
        let pictures = [1, 2, 3, 4, 5, 9, 32].map { LinkPicture.link(x: 14, y: 40, width: 392, count: $0) }
        check("링크 그림: 겹치지 않고 폭 안에 놓임", pictures.allSatisfy(apart) && [0, 1, 4, 5, 13].allSatisfy { apart(LinkPicture.tray(x: 14, y: 40, width: 392, count: $0)) })
        let two = pictures[1], three = pictures[2]
        check("링크 그림: 둘은 사슬 양쪽에, 셋은 가지로", two.wires.count == 1 && two.tiles[0].maxX < two.hub.minX && two.hub.maxX < two.tiles[1].minX
              && three.wires.count == 4 && three.tiles.allSatisfy { $0.minY > three.hub.midY })

        func find(_ v: NSView?) -> LinkBoardView? { (v as? LinkBoardView) ?? v?.subviews.lazy.compactMap { find($0) }.first }
        let window = app.settings.debugWindow
        NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
        await expect("링크 그림판: 지금 보는 폴더 안의 폴더들이 폴더 판에", { app.settings.model?.linkTray ?? [] }) {
            guard let board = find(window?.contentView), app.settings.model?.linkMarks.isEmpty == true else { return false }
            return dirs.allSatisfy { board.debugSpots[.folder($0)] != nil } && board.debugFits
        }
        guard let model = app.settings.model, let board = find(window?.contentView), dirs.allSatisfy({ board.debugSpots[.folder($0)] != nil }) else { return }
        func center(_ spot: LinkSpot) -> CGPoint { board.debugSpots[spot].map { CGPoint(x: $0.midX, y: $0.midY) } ?? .zero }
        func link(_ n: String) -> FolderLink? { model.links.first { $0.path == root + "/LINK/" + n } }
        let (a, b, c) = (dirs[0], dirs[1], dirs[2])

        // 끌어서 잇기: 놓기 전에 될 일을 보이고, Esc면 아무 일도 없다
        let before = FolderLink.list(member: nil).count
        board.debugMouse(.folder(b), to: center(.folder(a)), drop: false)
        check("링크 그림판: 폴더 위로 끌면 새 링크가 된다고 보임", board.moving && board.debugLanding == .make)
        board.debugCancel()
        check("링크 그림판: 그만두면 아무 일도 없음", !board.moving && FolderLink.list(member: nil).count == before)
        board.debugMouse(.folder(b), to: center(.folder(a)))
        await expect("링크 그림판: 폴더에 폴더를 놓으면 바로 링크가 되고 이름을 적음", { (model.links.map(\.path), board.debugNaming ?? "-") }) {
            link("02")?.members == [a, b] && board.debugNaming == "새 링크"
        }
        board.debugName("봄")
        await expect("링크 그림판: 그 자리에서 이름 고치기", { (model.links.map(\.name), model.linkNote?.text ?? "") }) { link("02")?.name == "봄" && board.debugNaming == nil }
        board.debugMouse(.folder(a), to: center(.folder(b)))
        check("링크 그림판: 둘만 이은 링크가 있으면 또 만들지 않음", model.linkNote?.text == "이미 연결된 폴더예요" && FolderLink.list(member: nil).count == before + 1)

        // 링크에 놓으면 더해지고 그림과 아이콘이 셋 이상의 것으로 바뀐다
        guard let spring = link("02"), let card = board.debugCard(spring.id) else { check("링크 그림판: 링크 카드", false); return }
        board.debugMouse(.folder(c), to: CGPoint(x: card.maxX - 20, y: card.minY + 60))
        await expect("링크 그림판: 링크에 놓으면 더해짐", { (link("02")?.members ?? [], model.linkNote?.text ?? "") }) {
            link("02")?.members.count == 3 && link("02")?.icon == "link-many" && spring.icon == "link" && board.debugFits && model.linkNote == nil
        }
        check("링크 그림판: 이은 폴더의 메뉴", board.debugMenu(.member(link: spring.id, dir: c)) == ["새 탭에서 열기", "이 링크에서 빼기"])
        board.debugMouse(.member(link: spring.id, dir: c), to: center(.member(link: spring.id, dir: a)), drop: false)
        check("링크 그림판: 제 링크 안에서는 놓을 자리가 없음", board.moving && board.debugLanding == nil)
        print("진단 처음: \(board.moving) \(String(describing: board.debugLanding)) \(board.debugWhy)")
        board.debugCancel()
        for turn in 0..<45 {
            let n = FolderLink.list(member: nil).count
            guard let old = FolderLink.list(member: nil).first(where: { $0.members.count == 3 && $0.members.contains(c) && $0.members.contains(b) && $0.path.hasPrefix(root + "/LINK/") }) else { print("진단: 지울 링크 없음"); break }
            _ = old.remove()
            NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
            for _ in 0..<200 where !(model.links.count == n - 1 && board.debugFits) { try? await Task.sleep(for: .milliseconds(20)) }
            board.debugMouse(.folder(b), to: center(.folder(a)))
            for _ in 0..<200 where board.debugNaming != "새 링크" { try? await Task.sleep(for: .milliseconds(50)) }
            func made() -> FolderLink? { model.links.first { $0.members.starts(with: [a, b]) && $0.path.hasPrefix(root + "/LINK/") } }
            board.debugName("봄")
            for _ in 0..<200 where !(made()?.name == "봄" && board.debugNaming == nil) { try? await Task.sleep(for: .milliseconds(50)) }
            board.debugMouse(.folder(a), to: center(.folder(b)))
            guard let new = made(), let card = board.debugCard(new.id) else { print("진단 \(turn): 새 링크 없음 \(board.debugWhy)"); break }
            board.debugMouse(.folder(c), to: CGPoint(x: card.maxX - 20, y: card.minY + 60))
            let first = board.debugWhy
            for _ in 0..<200 where !(made()?.members.count == 3 && board.debugFits && model.linkNote == nil) { try? await Task.sleep(for: .milliseconds(50)) }
            if made()?.members.count != 3 { print("진단 \(turn) 더하기 안 됨: \(first)"); break }
            _ = board.debugMenu(.member(link: new.id, dir: c))
            let to = center(.member(link: new.id, dir: a))
            board.debugMouse(.member(link: new.id, dir: c), to: to, drop: false)
            if board.moving && board.debugLanding == nil { print("진단 \(turn): 됨") } else {
                print("진단 \(turn): 안 됨 끌기=\(board.moving) 놓을 자리=\(String(describing: board.debugLanding)) to=\(to) 카드=\(String(describing: board.debugCard(new.id))) 높이=\(board.bounds.height) 맞음=\(board.debugFits) 폴더=\(model.linkTray.count) \(board.debugWhy)")
                for wait in [0, 20, 50, 200] {
                    board.debugCancel()
                    try? await Task.sleep(for: .milliseconds(wait))
                    board.debugMouse(.member(link: new.id, dir: c), to: center(.member(link: new.id, dir: a)), drop: false)
                    print("진단 \(turn) \(wait)ms 뒤: \(board.moving) \(String(describing: board.debugLanding)) \(board.debugWhy)")
                }
            }
            board.debugCancel()
        }

        // 쓸 수 없는 이름이면 알리고 원래대로
        board.debugRename(spring.id)
        board.debugName("봄/가을")
        await expect("링크 그림판: 쓸 수 없는 이름이면 알리고 그대로", { (model.linkNote?.text ?? "-", link("02")?.name ?? "-") }) { model.linkNote?.failed == true && link("02")?.name == "봄" }

        // 눌러서 고르고 한꺼번에 잇기
        for dir in dirs {
            board.debugMouse(.folder(dir))
            await expect("링크 그림판: 누르면 골라짐", { model.linkMarks }) { model.linkMarks.contains(dir) }
        }
        check("링크 그림판: 고른 수만큼 잇는 단추", !board.debugMake.isHidden && board.debugMake.title == "3개 연결하기")
        board.debugMake.performClick(nil)
        await expect("링크 그림판: 고른 폴더를 한꺼번에 이음", { (model.links.map(\.path), model.linkNote?.text ?? "") }) {
            link("03")?.members.count == 3 && model.linkMarks.isEmpty && board.debugMake.isHidden && board.debugNaming == "새 링크"
        }
        board.debugName("새 링크")

        // 모아 두는 폴더를 쓰지 않을 때: 고른 자리에
        await model.linkFolders([a, c], parent: root)
        check("링크 그림판: 고른 자리에 만들기", FileManager.default.fileExists(atPath: root + "/링크 - 새 링크 2"))
        for _ in 0..<40 where board.debugNaming == nil { try? await Task.sleep(for: .milliseconds(50)) }
        board.debugName("끝")
    }

    static func listTreeChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let root = makeDemoFolder("list-tree"), p = w.panes.active
        let fm = FileManager.default
        fm.createFile(atPath: root + "/회의록.md", contents: Data("root".utf8))
        p.newTab(path: root)
        defer { p.closeTab(); try? fm.removeItem(atPath: root) }
        func settle() async {
            for _ in 0..<60 {
                if !p.tab.loading { return }
                await wait(0.05)
            }
        }
        await settle()
        p.setStop(.list)
        p.setGroup(.none)
        p.toggleTree()
        await settle()
        guard let folder = p.tab.listing?.index(of: "문서") else { check("트리 보기: 문서 폴더", false); return }
        p.select(rows: [folder])
        check("트리 보기: 오른쪽 키로 펼치기", p.treeKey(right: true))
        await settle()
        let path = root + "/문서/회의록.md"
        guard let l = p.tab.listing, let child = l.index(of: path), let top = l.index(of: "회의록.md") else {
            check("트리 보기: 하위 항목과 같은 이름의 루트 항목", false)
            return
        }
        check("트리 보기: 펼침과 깊이", l[folder].expanded && l[child].depth == 1 && l[top].depth == 0)
        p.select(rows: [child])
        p.reload()
        await settle()
        // 하위 파일도 고정할 수 있다 (#180: 전에는 nil로 막았다)
        check("트리 보기: 다시 읽어도 하위 파일을 고름", p.selectedItems.map(\.path) == [path] && p.topState == false)

        // 펼친 하위 폴더의 맨 위에 고정 (#180, Windows와 같다): 그 폴더에 적고 그 단계 맨 위에 핀과 함께
        let docs = root + "/문서"
        func row(_ key: String) -> FileItem? { p.tab.listing.flatMap { l in l.index(of: key).map { l[$0] } } }
        func pinned(_ items: [FileItem?]) -> [Bool] { items.map { $0?.isTop == true } }
        let treeTab = p.current
        p.newTab(path: docs)
        await settle()
        let docsTab = p.current
        p.selectTab(treeTab)
        await settle()
        if let r = p.tab.listing?.index(of: path) { p.select(rows: [r]) }
        p.toggleTop()
        await wait(0.2)
        let parentRow = p.tab.listing?.index(of: "문서") ?? -9
        check("하위 고정: 펼친 폴더의 그 단계 맨 위에 핀과 함께, 같은 이름의 루트 파일은 그대로",
              p.tab.listing?.index(of: path) == parentRow + 1 && pinned([row(path), row("회의록.md")]) == [true, false]
                  && p.toast.text == "맨 위에 고정했어요" && p.debugPinMarks.filter { $0 == "회의록.md" }.count == 1)
        check("하위 고정: 고른 것은 그대로, 메뉴는 풀기", p.selectedItems.map(\.path) == [path] && p.topState == true && p.topTitle == "맨 위 고정 풀기")
        check("하위 고정: 그 폴더를 직접 연 다른 탭도 함께 바뀜", p.tabs[docsTab].listing.map { $0.count > 0 && $0[0].name == "회의록.md" && $0[0].isTop } == true)
        check("하위 고정: 위에 남는 고정 줄에는 넣지 않음", p.tab.listing?.leadingTops == 0)
        if let a = p.tab.listing?.index(of: "회의록.md"), let b = p.tab.listing?.index(of: docs + "/2026 주간보고.xlsx") { p.select(rows: [a, b]) }
        check("하위 고정: 여러 폴더를 섞어 골라도 고정할 수 있음 (일부만 고정이면 고정)", p.topState == false)
        p.toggleTop()
        await wait(0.2)
        check("하위 고정: 폴더마다 나눠 한 번에", p.toast.text == "2개를 맨 위에 고정했어요"
                  && pinned([row("회의록.md"), row(docs + "/2026 주간보고.xlsx"), row(path)]) == [true, true, true]
                  && p.tab.listing?.index(of: "회의록.md") == 0)
        p.reload()
        await settle()
        check("하위 고정: 다시 읽어도 남음", pinned([row("회의록.md"), row(docs + "/2026 주간보고.xlsx"), row(path)]) == [true, true, true])
        if let l = p.tab.listing { p.select(rows: IndexSet([l.index(of: "회의록.md"), l.index(of: path), l.index(of: docs + "/2026 주간보고.xlsx")].compactMap { $0 })) }
        check("하위 고정: 모두 고정이면 메뉴는 풀기", p.topState == true)
        p.toggleTop()
        await wait(0.2)
        check("하위 고정: 풀면 그 단계의 이름순으로", p.toast.text == "맨 위 고정을 풀었어요" && pinned([row("회의록.md"), row(docs + "/2026 주간보고.xlsx"), row(path)]) == [false, false, false]
                  && p.tab.listing?.index(of: docs + "/2026 주간보고.xlsx") == (p.tab.listing?.index(of: "문서") ?? -9) + 1
                  && p.tabs[docsTab].listing.map { $0.count > 0 && !$0[0].isTop } == true)
        p.closeTab(docsTab)
        p.selectTab(docsTab < treeTab ? treeTab - 1 : treeTab)
        await settle()
        if let r = p.tab.listing?.index(of: path) { p.select(rows: [r]) }
        p.copySelection()
        check("트리 보기: 복사는 하위 파일의 실제 경로", FileClipboard.read() == [path])
        if let list = p.tab.listing, let rootRow = list.index(of: "회의록.md"), let childRow = list.index(of: path) {
            p.select(rows: [rootRow, childRow])
            p.copySelection()
            check("트리 보기: 다른 폴더끼리는 복사만", FileClipboard.copyOnly && FileClipboard.read().count == 2)
            p.select(rows: [childRow])
        }
        check("트리 보기: 파일에서 왼쪽 키는 부모로", p.treeKey(right: false) && p.selectedItems.first?.name == "문서")
        p.setFilter("회의록")
        check("트리 보기: 부모와 이름이 같은 두 파일을 남김", p.tab.listing?.count == 3)
        p.setFilter("")
        guard let parent = p.tab.listing?.index(of: "문서") else { check("트리 보기: 거르기 풀기", false); return }
        p.select(rows: [parent])
        check("트리 보기: 왼쪽 키로 접기", p.treeKey(right: false))
        await settle()
        check("트리 보기: 접으면 루트 파일만 남음", p.tab.listing?.index(of: path) == nil && p.tab.listing?.index(of: "회의록.md") != nil)
    }

    /// 사이드바 폴더 트리 (공용 규칙 sakadu::side_tree. Windows와 같다): 지금 폴더 따라 펼치기, 접기 표시, 키보드 → ←,
    /// 숨김 폴더, 패키지 빼기, 읽는 중·열 수 없음 안내 줄, 칸이 읽은 목록으로 고치기
    static func sidebarTreeChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let fm = FileManager.default, side = w.sidebar, p = w.panes.active
        let demo = makeDemoFolder("tree")
        let locked = demo + "/잠금"
        defer {
            try? fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: locked)
            try? fm.removeItem(atPath: demo)
        }
        for d in [".숨김/안", "앱.app/Contents", "잠금/안"] { try? fm.createDirectory(atPath: demo + "/" + d, withIntermediateDirectories: true) }
        func until(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<30 {
                if ok() { return true }
                await wait(0.1)
            }
            return ok()
        }
        func row(_ path: String) -> (path: String, title: String, depth: Int, twist: Int, note: Bool)? { side.debugTree.first { $0.path == path } }
        func next(_ path: String) -> (path: String, title: String, depth: Int, twist: Int, note: Bool)? {
            let t = side.debugTree
            return t.firstIndex { $0.path == path }.flatMap { $0 + 1 < t.count ? t[$0 + 1] : nil }
        }
        let jeju = demo + "/사진/제주".decomposedStringWithCanonicalMapping, photos = demo + "/사진".decomposedStringWithCanonicalMapping
        // 늘 보일 곳이 없으면 이 Mac › 디스크 아래에서 지금 폴더의 조상들을 펼친다 (지금 폴더 자신은 펼치지 않는다)
        side.placeKeys = []
        side.debugRefill()
        p.go(jeju)
        let followed = await until { side.treeReads == 0 && row(jeju) != nil }
        check("트리: 지금 폴더를 따라 이 Mac › 디스크 › … 까지 펼침", followed && side.computerOpen && row("/")?.twist == 2 && row(demo)?.twist == 2 && row(photos)?.twist == 2
                  && row(jeju).map { $0.depth == row(photos)!.depth + 1 && $0.twist == 0 } == true)
        check("트리: 하위 폴더가 없는 폴더는 접기 표시가 없고, 있는 폴더는 접힘", row(demo + "/문서".decomposedStringWithCanonicalMapping)?.twist == 0 && row(locked)?.twist == 1)
        check("트리: 숨김 폴더(지금 폴더로 가는 길이 아닌 것)와 앱 같은 패키지는 뺌", row(demo + "/.숨김") == nil && row(demo + "/앱.app") == nil && row(demo)?.title == (demo as NSString).lastPathComponent)
        check("트리: 지금 폴더 줄은 떠 있는 카드", side.debugIsCurrent(path: jeju))
        // 누르기: 접고 펼친다 (읽어 둔 것은 다시 읽지 않는다)
        side.debugClickTwist(path: photos)
        check("트리: 펼친 줄의 접기 표시를 누르면 접혀 하위 줄이 빠짐", row(photos)?.twist == 1 && row(jeju) == nil)
        side.debugClickTwist(path: photos)
        // 다시 펼치면 읽어 둔 하위 줄을 바로 보이고 뒤에서 새로 읽는다 (Windows와 같다: 그사이 바뀐 것을 잡는다)
        check("트리: 다시 누르면 읽어 둔 것으로 바로 펼치고 새로 읽음", row(photos)?.twist == 2 && row(jeju) != nil && side.treeReads > 0)
        check("트리: 새로 읽은 뒤에도 그대로", await until { side.treeReads == 0 } && row(jeju) != nil)
        // 키보드 → ← (Windows tree_key_right·left)
        side.debugSelect(path: photos)
        check("트리: 펼친 줄에서 →는 첫 하위 줄로", side.treeKey(right: true) && side.debugSelectedPath == jeju)
        check("트리: 하위가 없는 줄에서 ←는 부모 줄로", side.treeKey(right: false) && side.debugSelectedPath == photos)
        check("트리: 펼친 줄에서 ←는 접음 (고른 줄은 그대로)", side.treeKey(right: false) && row(photos)?.twist == 1 && side.debugSelectedPath == photos)
        check("트리: 접힌 줄에서 →는 펼침", side.treeKey(right: true) && row(photos)?.twist == 2 && side.debugSelectedPath == photos)
        // 읽는 중 → 열 수 없음: 읽지 못하는 폴더를 펼친다
        try? fm.setAttributes([.posixPermissions: 0o000], ofItemAtPath: locked)
        side.debugClickTwist(path: locked)
        check("트리: 펼치면 읽는 동안 '읽는 중…' 안내 줄", next(locked).map { $0.note && $0.title == "읽는 중…" && $0.depth == row(locked)!.depth + 1 } == true)
        check("트리: 읽지 못하면 '열 수 없어요' 안내 줄", await until { side.treeReads == 0 && next(locked)?.title == "열 수 없어요" } && next(locked)?.note == true)
        side.debugClickTwist(path: locked)
        try? fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: locked)
        // 숨김 항목 보기를 켜면 숨김 폴더도
        side.showHidden = true
        check("트리: 숨김 항목 보기를 켜면 숨김 폴더도 보임", row(demo + "/.숨김") != nil)
        side.showHidden = false
        check("트리: 끄면 다시 뺌", row(demo + "/.숨김") == nil)
        // 칸이 그 폴더를 다시 읽으면 트리도 고친다 (Windows observe)
        try? fm.createDirectory(atPath: demo + "/새 폴더".decomposedStringWithCanonicalMapping, withIntermediateDirectories: true)
        p.go(demo)
        check("트리: 칸이 읽은 목록으로 새 하위 폴더를 더함", await until { !p.tab.loading && row(demo + "/새 폴더".decomposedStringWithCanonicalMapping) != nil })
        // 다음 시험을 위해 처음처럼 (늘 보일 곳은 저장된 것, 홈)
        side.setComputerOpen(false)
        side.placeKeys = w.store.places
        side.debugRefill()
        p.go(NSHomeDirectory())
        _ = await until { !p.tab.loading && side.treeReads == 0 }
        side.setComputerOpen(false)
    }

    /// 시험 폴더를 만든다 (임시 폴더 안. 한글 이름은 맥이 저장하는 나뉜 꼴로). 디스크의 실제 경로를 돌려준다
    static func makeDemoFolder(_ tag: String) -> String {
        let fm = FileManager.default
        let root = (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-\(tag)-\(getpid())")
        try? fm.removeItem(atPath: root)
        let files = ["문서/2026 주간보고.xlsx", "문서/회의록.md", "사진/제주/바다.jpg", "사진/제주/오름.heic", "업무/견적서 2026.pdf", "업무/계약서 초안.pages"]
        for f in files {
            let path = (root as NSString).appendingPathComponent(f.decomposedStringWithCanonicalMapping)
            try? fm.createDirectory(atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
            fm.createFile(atPath: path, contents: Data("x".utf8))
        }
        var buf = [CChar](repeating: 0, count: Int(PATH_MAX))
        guard realpath(root, &buf) != nil else { return root }
        return buf.withUnsafeBufferPointer { String(cString: $0.baseAddress!) }
    }

    /// 폴더 감시: 연 폴더에 파일이 생기거나 이름이 바뀌거나 없어지면 목록이 저절로 따라간다. 숨은 탭은 고를 때 따라간다
    static func watchChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("watch")
        defer { try? FileManager.default.removeItem(atPath: demo) }
        let p = w.panes.active
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0) } } ?? [] }
        /// 목록이 그렇게 될 때까지 (길어도 3초) 기다린다
        func until(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<30 {
                if ok() { return true }
                await wait(0.1)
            }
            return ok()
        }
        p.go(demo)
        await wait(0.5)
        let a = (demo as NSString).appendingPathComponent("새 파일.txt"), b = (demo as NSString).appendingPathComponent("고친 이름.txt")
        FileManager.default.createFile(atPath: a, contents: Data("x".utf8))
        check("감시: 새 파일이 목록에 나타남", await until { names().contains { $0.precomposedStringWithCanonicalMapping == "새 파일.txt" } })
        try? FileManager.default.moveItem(atPath: a, toPath: b)
        check("감시: 이름 바꾼 것을 따라감", await until { names().contains { $0.precomposedStringWithCanonicalMapping == "고친 이름.txt" } && !names().contains { $0.precomposedStringWithCanonicalMapping == "새 파일.txt" } })
        p.newTab(path: NSHomeDirectory())
        await wait(0.5)
        try? FileManager.default.removeItem(atPath: b)
        await wait(0.6)
        p.selectTab(p.current - 1)
        check("감시: 숨은 탭은 고를 때 따라감", await until { p.tab.path == demo && !p.tab.loading && !names().contains { $0.precomposedStringWithCanonicalMapping == "고친 이름.txt" } })
        // 다른 앱에 갔다 오면: 그 사이 내용이 바뀐 파일(폴더 감시에 오지 않는다)의 크기가 따라간다
        let grown = (demo as NSString).appendingPathComponent("자라는 파일.txt")
        FileManager.default.createFile(atPath: grown, contents: Data("x".utf8))
        func size(_ name: String) -> UInt64? {
            guard let l = p.tab.listing else { return nil }
            for i in 0..<l.count where l.name(at: i).precomposedStringWithCanonicalMapping == name { return l[i].size }
            return nil
        }
        _ = await until { size("자라는 파일.txt") == 1 }
        if let h = FileHandle(forWritingAtPath: grown) { h.seekToEndOfFile(); h.write(Data("yyyy".utf8)); try? h.close() }
        await wait(0.3)
        w.refreshAfterAway()
        check("감시: 앱이 다시 앞에 오면 내용이 바뀐 파일도 따라감", await until { size("자라는 파일.txt") == 5 })
        // 읽는 도중에 숨은 탭이 된 것: 그 사이의 변화 알림을 버리지 않는다 (읽던 결과를 버리고 고를 때 다시 읽는다)
        let (mine, other) = (p.current, p.current + 1)
        let shown = p.tab
        p.reload()
        p.selectTab(other)
        p.folderChanged(demo)
        await wait(0.6)
        check("감시: 읽는 중에 숨은 탭이 바뀌면 읽던 목록을 쓰지 않음", shown.listing == nil && !shown.loading)
        p.selectTab(mine)
        check("감시: 그 탭을 고르면 다시 읽음", await until { p.tab === shown && !shown.loading && shown.listing != nil })
        // 숨김 파일 보기를 바꾸면 숨은 탭도 따라간다
        FileManager.default.createFile(atPath: (demo as NSString).appendingPathComponent(".몰래"), contents: Data("x".utf8))
        let hiddenBefore = w.showHidden
        w.panes.setShowHidden(false)
        _ = await until { !shown.loading && shown.listing != nil }
        p.selectTab(other)
        w.panes.setShowHidden(true)
        p.selectTab(mine)
        check("숨김 파일 보기: 켜면 숨은 탭도 고를 때 따라감", await until { !shown.loading && names().contains { $0.precomposedStringWithCanonicalMapping == ".몰래" } })
        p.selectTab(other)
        w.panes.setShowHidden(false)
        p.selectTab(mine)
        check("숨김 파일 보기: 끄면 숨은 탭도 고를 때 따라감", await until { !shown.loading && shown.listing != nil && !names().contains { $0.precomposedStringWithCanonicalMapping == ".몰래" } })
        w.panes.setShowHidden(hiddenBefore)
        p.closeTab(p.current + 1)
        p.go(NSHomeDirectory())
        await wait(0.3)
    }

    /// 칸·탭 키보드: ⌥⌘→/← 메뉴, 목록의 Tab/⇧Tab, ⌃Tab 탭, ⌘W로 칸 접기, 작업 공간을 오가도 탭이 남는지. 4칸에서 시작한다
    /// 설정 창. 사용자의 search.txt는 건드리지 않는다: 저장하는 길을 가짜로 바꿔서 본다
    /// (파일에 적는 규칙은 Rust 시험 `search::tests`가 본다)
    static func settingsChecks(check: (String, Bool) -> Void) {
        let item = NSApp.mainMenu?.items.first?.submenu?.items.first { $0.keyEquivalent == "," }
        check("설정: 앱 메뉴에 설정… ⌘,", item?.title == "설정…" && item?.keyEquivalentModifierMask == .command && item?.action != nil)
        guard let app = NSApp.delegate as? AppDelegate else { return check("설정: 창 띄우기", false) }
        var saved: [Bool] = [], told: [Bool] = [], canSave = true
        // 찾을 곳도 가짜 저장 길로: 값은 이 상자에만 남는다
        final class FakePlaces { var icloud = false; var folders = ["/Volumes/NAS/사진"]; var canSave = true; var picks: [String] = [] }
        let fake = FakePlaces()
        var placesChanged = 0
        let places = SearchPlaces(
            icloud: { fake.icloud },
            setICloud: { on in if fake.canSave { fake.icloud = on }; return fake.canSave },
            folders: { fake.folders },
            add: { p in guard fake.canSave, !fake.folders.contains(p) else { return false }; fake.folders.append(p); return true },
            remove: { p in guard fake.canSave, let i = fake.folders.firstIndex(of: p) else { return false }; fake.folders.remove(at: i); return true },
            pick: { fake.picks })
        let model = SettingsModel(indexAtStartup: false, save: { saved.append($0); return canSave }, onChange: { told.append($0) },
                                  places: places, onPlaces: { placesChanged += 1 })
        app.settings.show { model }
        check("설정: 창이 뜸 (제목 '설정')", app.settings.isVisible && app.settings.model === model)
        model.indexAtStartup = true
        check("설정: 켜면 저장하고 찾기에 알림", saved == [true] && told == [true] && !model.failed)
        canSave = false
        model.indexAtStartup = false
        check("설정: 저장하지 못하면 스위치를 되돌리고 알림", model.indexAtStartup && model.failed && told == [true])
        check("설정: 찾을 곳을 저장된 값으로 보임", !model.icloud && model.folders == ["/Volumes/NAS/사진"] && placesChanged == 0)
        model.icloud = true
        check("설정: iCloud Drive를 켜면 저장하고 찾기에 알림", fake.icloud && placesChanged == 1 && !model.failed)
        fake.picks = ["/Volumes/USB", "/Volumes/NAS/사진"]
        model.pickFolders()
        check("설정: 폴더 더하기 (이미 있는 것은 그대로)", model.folders == ["/Volumes/NAS/사진", "/Volumes/USB"] && fake.folders == model.folders && placesChanged == 2 && !model.failed)
        fake.picks = []
        model.pickFolders()
        check("설정: 고르다 그만두면 그대로", model.folders.count == 2 && placesChanged == 2)
        model.removeFolder("/Volumes/NAS/사진")
        check("설정: 폴더 빼기", model.folders == ["/Volumes/USB"] && fake.folders == model.folders && placesChanged == 3)
        fake.canSave = false
        model.icloud = false
        model.removeFolder("/Volumes/USB")
        model.addFolders(["/Volumes/다른 곳"])
        check("설정: 찾을 곳을 저장하지 못하면 그대로 두고 알림", model.icloud && model.folders == ["/Volumes/USB"] && model.failed && placesChanged == 3)
        app.settings.close()
        check("설정: 창 닫기", !app.settings.isVisible)
        app.settings.forget()
    }

    static func keyboardChecks(_ w: MainWindowController, first: PaneViewController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        func key(_ chars: String, _ code: UInt16, _ mods: NSEvent.ModifierFlags) -> NSEvent {
            NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: mods, timestamp: 0, windowNumber: w.window?.windowNumber ?? 0,
                             context: nil, characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code)!
        }
        let right = String(UnicodeScalar(NSRightArrowFunctionKey)!), left = String(UnicodeScalar(NSLeftArrowFunctionKey)!)
        let menu = NSApp.mainMenu!
        /// 그 단축키를 가진 메뉴 항목을 찾아, 켜져 있으면 그 동작을 창에 보낸다.
        /// (메뉴에 키를 직접 넣으면 키를 받는 창으로만 가서, 맥이 잠겨 있으면 닿지 않는다)
        func press(_ e: NSEvent) async -> Bool {
            let want = e.modifierFlags.intersection([.command, .option, .control, .shift])
            func find(_ m: NSMenu) -> NSMenuItem? {
                for item in m.items {
                    if let sub = item.submenu, let hit = find(sub) { return hit }
                    if item.keyEquivalent == e.charactersIgnoringModifiers, item.keyEquivalentModifierMask.intersection([.command, .option, .control, .shift]) == want { return item }
                }
                return nil
            }
            guard let item = find(menu), let action = item.action, w.validateMenuItem(item) else { return false }
            return NSApp.sendAction(action, to: w, from: item)
        }
        check("⌥⌘→ 다음 칸 (메뉴)", await press(key(right, 124, [.option, .command, .numericPad, .function])) && w.panes.activeIndex == 1)
        check("⌥⌘← 이전 칸 (메뉴)", await press(key(left, 123, [.option, .command, .numericPad, .function])) && w.panes.activeIndex == 0)
        w.panes.active.table.keyDown(with: key("\t", 48, []))
        check("목록에서 Tab은 다음 칸", w.panes.activeIndex == 1)
        w.panes.active.table.keyDown(with: key("\u{19}", 48, [.shift]))
        check("⇧Tab은 이전 칸", w.panes.activeIndex == 0)
        w.panes.active.table.keyDown(with: key("\u{19}", 48, [.shift]))
        check("첫 칸에서 ⇧Tab이면 마지막 칸으로 돈다", w.panes.activeIndex == 3)

        let p = w.panes.active
        p.newTab()
        await wait(0.3)
        check("⌃Tab 다음 탭 (메뉴, 끝에서 처음으로)", await press(key("\t", 48, [.control])) && p.current == 0)
        check("⌃⇧Tab 이전 탭 (메뉴)", await press(key("\t", 48, [.control, .shift])) && p.current == 1)
        w.closeTabOrWindow(nil)
        check("탭이 여럿이면 ⌘W는 탭만 닫음", p.tabs.count == 1 && w.panes.layout == .four)
        w.closeTabOrWindow(nil)
        check("칸의 마지막 탭에서 ⌘W는 그 칸만 접음", w.panes.layout == .three && !w.panes.panes.contains { $0 === p } && w.window?.isVisible == true)
        check("남은 칸이 그대로", w.panes.panes.contains { $0 === first })

        // 작업 공간을 오가도 떠난 공간의 탭이 남는다 (하나뿐이면 시험용 공간을 잠시 더한다)
        let added = w.workspaceNames.count < 2
        if added { w.debugAddWorkspace() }
        let home = w.currentWorkspaceIndex, other = home == 0 ? 1 : 0
        let a = w.panes.active
        a.newTab(path: "/Applications")
        await wait(0.3)
        let before = a.tabs.map(\.path)
        w.switchWorkspace(other)
        await wait(0.3)
        w.switchWorkspace(home)
        await wait(0.3)
        check("작업 공간을 다녀와도 탭이 남음", w.panes.active.tabs.map(\.path) == before && w.panes.active.tab.path == "/Applications")
        w.panes.active.closeTab()
        if added { w.debugRemoveLastWorkspace() }
    }

    /// 끌 때 저장하고 켤 때 복원하기 (임시 설정 폴더에서만: 사용자의 설정 파일은 건드리지 않는다)
    @MainActor
    /// 즐겨찾기의 그룹과 이름 붙이기 (임시 설정 폴더의 즐겨찾기로 본다). 끝나면 넣은 것을 뺀다
    static func favoriteGroupChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let side = w.sidebar
        let config = configFolder
        func fileText() -> String { (try? String(contentsOfFile: config + "/favorites.txt", encoding: .utf8)) ?? "" }
        let start = side.debugFavorites
        w.addFavorites([("/usr", true), ("/Library", true), ("/System", true)])
        let (usr, lib, sys) = (Fmt.displayName("/usr"), Fmt.displayName("/Library"), Fmt.displayName("/System"))
        check("즐겨찾기 그룹: 준비", side.debugFavorites == start + [usr, lib, sys])

        check("새 그룹: 즐겨찾기 구역 이름의 우클릭 메뉴", side.debugMenu(title: nil)?.items.map(\.title) == ["새 그룹"])
        check("새 그룹: 만들면 맨 끝에 생기고 이름을 바로 고칠 수 있음", side.debugPick("새 그룹", in: side.debugMenu(title: nil)) && side.debugFavorites.last == "#새 그룹" && side.isRenamingRow)
        side.debugCommitRowRename(" 업무 ")
        check("새 그룹: 고친 이름이 사이드바와 파일에 남음", !side.isRenamingRow && side.debugFavorites.last == "#업무" && fileText().contains("group\t업무\topen"))
        check("그룹으로 옮기기: 즐겨찾기 줄의 우클릭 메뉴", side.debugMenu(title: usr)?.items.map(\.title) == ["열기", "새 탭에서 열기", "", "이름 바꾸기…", "그룹으로 옮기기", "즐겨찾기에서 빼기"]
                  && side.debugMenu(title: usr)?.items[4].submenu?.items.map(\.title) == ["그룹 없음", "", "업무"])
        check("그룹으로 옮기기: 그 그룹의 끝으로 들어가고 들여 써 보임", side.debugPick("그룹으로 옮기기/업무", in: side.debugMenu(title: usr)) && side.debugFavorites == start + [lib, sys, "#업무", "·" + usr])
        check("그룹으로 옮기기: 지금 있는 그룹에 표시", side.debugMenu(title: usr)?.items[4].submenu?.items.first { $0.title == "업무" }?.state == .on)

        // 이름 붙이기: 그 줄의 이름 자리에서 바로
        check("이름 붙이기: 우클릭 › 이름 바꾸기…로 입력 칸이 뜸", side.debugPick("이름 바꾸기…", in: side.debugMenu(title: usr)) && side.isRenamingRow)
        side.debugCommitRowRename("도구")
        check("이름 붙이기: 붙인 이름이 사이드바와 파일에 남음 (폴더 이름은 그대로)", side.debugFavorites.last == "·도구" && fileText().contains("item\t도구\t/usr\tdir") && FileManager.default.fileExists(atPath: "/usr"))
        side.beginFavoriteRename(path: "/usr")
        side.debugCancelRowRename()
        side.beginFavoriteRename(path: "/usr")
        side.debugCommitRowRename("도구")
        check("이름 붙이기: Esc와 그대로 둔 이름은 바꾸지 않음", side.debugFavorites.last == "·도구" && !side.isRenamingRow)
        side.beginFavoriteRename(path: "/usr")
        side.debugCommitRowRename("  ")
        check("이름 붙이기: 비우면 원래 이름으로", side.debugFavorites.last == "·" + usr && fileText().contains("item\tusr\t/usr\tdir"))
        side.beginFavoriteRename(path: "/Library")
        check("이름 붙이기: 맥의 표시 이름으로 보이던 줄을 그대로 두면 적지 않음", side.isRenamingRow)
        side.debugCommitRowRename(lib)
        check("이름 붙이기: 그대로 둔 줄의 저장된 이름은 그대로", fileText().contains("item\tLibrary\t/Library\tdir"))

        // 접고 펼치기: 머리 줄을 누른다
        side.debugClick(title: "업무")
        check("그룹 접기: 머리 줄을 누르면 안의 줄이 숨고 파일에 남음", side.debugFavorites == start + [lib, sys, "#업무-"] && fileText().contains("group\t업무\tclosed"))
        let again = MainWindowController(persists: false)
        await wait(0.3)
        check("그룹: 다시 켜도 그대로", again.sidebar.debugFavorites == side.debugFavorites)
        again.window?.close()
        side.debugClick(title: "업무")
        check("그룹 펴기: 다시 누르면 펼쳐짐", side.debugFavorites == start + [lib, sys, "#업무", "·" + usr])

        // 끌어서 순서 바꾸기: 틈은 즐겨찾기 구역의 보이는 줄 사이 (끄는 줄도 센다)
        let n = start.count
        check("끌어 옮기기: 즐겨찾기 줄과 그룹 머리 줄만 끌 수 있음", side.debugCanDrag(title: lib) && side.debugCanDrag(title: "업무") && !side.debugCanDrag(title: Fmt.displayName("/")))
        check("끌어 옮기기: 줄 사이에 놓으면 그 자리로", side.debugDragFavorite(sys, toGap: n) && side.debugFavorites == start + [sys, lib, "#업무", "·" + usr])
        check("끌어 옮기기: 다른 줄 위에 놓으면 그 줄 위로", side.debugDragFavorite(lib, onto: sys) && side.debugFavorites == start + [lib, sys, "#업무", "·" + usr])
        check("끌어 옮기기: 그룹 머리 줄 위에 놓으면 그 그룹의 끝으로", side.debugDragFavorite(sys, onto: "업무") && side.debugFavorites == start + [lib, "#업무", "·" + usr, "·" + sys])
        check("끌어 옮기기: 그룹 안에서 순서 바꾸기", side.debugDragFavorite(sys, toGap: n + 2) && side.debugFavorites == start + [lib, "#업무", "·" + sys, "·" + usr])
        check("끌어 옮기기: 그룹 밖으로 꺼내기", side.debugDragFavorite(sys, toGap: n) && side.debugFavorites == start + [sys, lib, "#업무", "·" + usr] && fileText().contains("item\tSystem\t/System\tdir"))
        w.editFavorites(.newGroup)
        side.debugCommitRowRename("사진")
        check("끌어 옮기기: 그룹은 그룹끼리 자리를 바꿈 (안의 줄도 함께)", side.debugDragFavorite("사진", toGap: 0) && side.debugFavorites == start + [sys, lib, "#사진", "#업무", "·" + usr])
        let saved = side.debugFavorites
        let reordered = MainWindowController(persists: false)
        await wait(0.3)
        check("끌어 옮기기: 다시 켜도 그 순서", reordered.sidebar.debugFavorites == saved)
        reordered.window?.close()
        check("끌어 옮기기: 제자리에 놓으면 그대로", side.debugDragFavorite(sys, toGap: n) && side.debugDragFavorite(sys, toGap: n + 1) && side.debugFavorites == saved)
        w.editFavorites(.removeGroup(0, keepItems: false))
        _ = side.debugDragFavorite(lib, toGap: n)

        // 그룹 이름 바꾸기·풀기·지우기
        check("그룹: 머리 줄의 우클릭 메뉴", side.debugMenu(title: "업무")?.items.map(\.title) == ["이름 바꾸기…", "", "그룹 풀기", "그룹 지우기"])
        _ = side.debugPick("이름 바꾸기…", in: side.debugMenu(title: "업무"))
        side.debugCommitRowRename("일")
        check("그룹 이름 바꾸기", side.debugFavorites.contains("#일") && fileText().contains("group\t일\topen"))
        var asked: [String] = []
        let ask = w.confirmDeleteGroup
        w.confirmDeleteGroup = { name, n in asked.append("\(name) \(n)"); return false }
        _ = side.debugPick("그룹 지우기", in: side.debugMenu(title: "일"))
        check("그룹 지우기: 안에 줄이 있으면 먼저 묻고, 취소하면 그대로", asked == ["일 1"] && side.debugFavorites == start + [lib, sys, "#일", "·" + usr])
        _ = side.debugPick("그룹 풀기", in: side.debugMenu(title: "일"))
        check("그룹 풀기: 그룹만 없어지고 안의 줄은 그룹 없는 자리 끝으로", side.debugFavorites == start + [lib, sys, usr] && !fileText().contains("group\t"))
        check("그룹이 없으면 '그룹으로 옮기기'도 없음", side.debugMenu(title: usr)?.items.map(\.title).contains("그룹으로 옮기기") == false)
        w.editFavorites(.newGroup)
        side.debugCancelRowRename()
        asked = []
        _ = side.debugPick("그룹 지우기", in: side.debugMenu(title: "새 그룹"))
        check("그룹 지우기: 빈 그룹은 묻지 않고 지움", asked.isEmpty && side.debugFavorites == start + [lib, sys, usr])
        w.editFavorites(.newGroup)
        side.debugCancelRowRename()
        w.editFavorites(.move("/usr", group: 0, index: 0))
        w.confirmDeleteGroup = { _, _ in true }
        _ = side.debugPick("그룹 지우기", in: side.debugMenu(title: "새 그룹"))
        check("그룹 지우기: 지우면 안의 줄도 즐겨찾기에서 빠짐 (폴더는 그대로)", side.debugFavorites == start + [lib, sys] && FileManager.default.fileExists(atPath: "/usr"))
        w.confirmDeleteGroup = ask
        w.removeFavorite("/Library")
        w.removeFavorite("/System")
        check("즐겨찾기 그룹: 시험 뒤 처음대로", side.debugFavorites == start)
    }

    /// 설정 창의 작업 공간: 색 고르기와 순서 바꾸기 (임시 설정 폴더의 작업 공간으로 본다). 끝나면 만든 공간을 지운다
    static func spaceSettingsChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        guard let app = NSApp.delegate as? AppDelegate else { return check("설정의 작업 공간: 준비", false) }
        let config = configFolder
        func fileText() -> String { (try? String(contentsOfFile: config + "/workspaces.txt", encoding: .utf8)) ?? "" }
        func names() -> [String] { w.workspaceNames.map(\.0) }
        w.newWorkspace(nil)
        await wait(0.3)
        w.sidebar.debugCommitRename("정산")
        check("설정의 작업 공간: 준비 (기본, 정산)", names() == ["기본", "정산"] && w.currentWorkspaceIndex == 1)
        // 기본 아이콘: 공용 코드의 목록 그대로이고, 하나하나에 맥의 그림(또는 글자)이 있다
        let builtins = WorkspaceStore.builtinIcons
        check("기본 아이콘: 공용 코드의 마흔 개, 세 묶음 (기간·업무·일상)", builtins.count == 40 && builtins.first == BuiltinIcon(id: "day", name: "일간", groupStart: false)
                  && builtins.filter(\.groupStart).map(\.id) == ["project", "home"])
        let noArt = builtins.filter { BuiltinArt.icon(for: $0.id) == nil }
        check("기본 아이콘: 모두 사카두 그림이 있음 (공용 아이콘 표의 ws-. 없는 것: \(noArt.map(\.id)))", noArt.isEmpty)
        let arts = builtins.map { BuiltinArt.icon(for: $0.id) ?? "" }
        check("기본 아이콘: 그림이 서로 다르고 고르지 않았을 때의 그림과도 다름", Set(arts).count == arts.count && !arts.contains(BuiltinArt.plain))
        func tilePNG(_ builtin: String?) -> Data { WorkspaceSwitch.tile(color: .systemBlue, side: 20, builtin: builtin).tiffRepresentation ?? Data() }
        check("기본 아이콘: 고르면 판의 그림이 바뀜 (모르는 이름은 고르지 않은 그림)", tilePNG("team") != tilePNG(nil) && tilePNG("day") != tilePNG(nil) && tilePNG("team") != tilePNG("day") && tilePNG("nope") == tilePNG(nil))
        check("설정의 작업 공간: 고를 색은 공용 코드의 여섯에 '강조 색'", WorkspaceDesk.colors.map(\.key) == ["", "blue", "purple", "orange", "green", "pink", "teal"])
        // 그림 고르는 창은 띄우지 않고 고른 것처럼 돌려준다
        var picked: String?
        var desk = w.workspaceDesk
        desk.pickIcon = { picked }
        let model = SettingsModel(indexAtStartup: false, save: { _ in true }, onChange: { _ in },
                                  places: SearchPlaces(icloud: { false }, setICloud: { _ in true }, folders: { [] }, add: { _ in true }, remove: { _ in true }, pick: { [] }),
                                  onPlaces: {}, spaces: desk)
        app.settings.show { model }
        check("설정의 작업 공간: 목록과 지금 공간을 보임", model.spaces.map(\.name) == names() && model.currentSpace == 1)
        let colorBefore = w.workspaceNames[1].1
        let color0 = w.workspaceNames[0].1
        model.setColor(1, colorBefore == "green" ? "pink" : "green")
        let color = colorBefore == "green" ? "pink" : "green"
        check("색 고르기: 설정·사이드바·파일에 남음", model.spaces[1].color == color && w.workspaceNames[1].1 == color && fileText().contains("wscolor=\(color)"))
        model.setColor(1, "red")
        check("색 고르기: 없는 색은 받지 않음", model.spaces[1].color == color)
        // 지금 칸 테두리에 섞는 색: 지금 작업 공간의 색을 따른다 (모든 칸에. 색을 비우면 설정의 강조 색: Windows와 같다)
        func sameColor(_ a: NSColor, _ b: NSColor) -> Bool {
            var same = false
            w.window?.effectiveAppearance.performAsCurrentDrawingAppearance {
                same = a.usingColorSpace(.sRGB).map { [$0.redComponent, $0.greenComponent, $0.blueComponent] } == b.usingColorSpace(.sRGB).map { [$0.redComponent, $0.greenComponent, $0.blueComponent] }
            }
            return same
        }
        check("지금 칸 테두리 색: 지금 작업 공간의 색", w.panes.panes.allSatisfy { sameColor($0.debugMarkColor, Pal.workspace(color)) } && !sameColor(Pal.workspace(color), Pal.workspace("")))
        check("강조 색: 지금 작업 공간의 색 (선택·지금 탭이 이 색을 쓴다)", sameColor(Pal.accent, Pal.workspace(color)) && Pal.accentKey == color)
        model.setColor(1, "")
        check("색 고르기: '강조 색'은 색을 비움", w.workspaceNames[1].1.isEmpty)
        check("지금 칸 테두리 색: 색을 비운 공간은 설정의 강조 색 (기본 파랑)",
              w.panes.panes.allSatisfy { sameColor($0.debugMarkColor, Pal.workspace("")) } && Pal.accentKey == w.store.accent && sameColor(Pal.accent, Pal.workspace("")))
        model.setColor(1, color)
        model.setColor(0, color == "green" ? "pink" : "green")
        w.switchWorkspace(0)
        check("지금 칸 테두리 색: 작업 공간을 바꾸면 그 공간의 색 (새로 짠 칸에도)", w.panes.panes.allSatisfy { sameColor($0.debugMarkColor, Pal.workspace(color == "green" ? "pink" : "green")) })
        w.switchWorkspace(1)
        model.setColor(0, color0)

        // 아이콘: PNG 그림을 골라 넣는다 (사본이 임시 설정 폴더의 icons에 들어간다)
        let art = NSTemporaryDirectory() + "sakadu-selftest-icon-\(ProcessInfo.processInfo.processIdentifier)"
        try? FileManager.default.createDirectory(atPath: art, withIntermediateDirectories: true)
        let (png, text) = (art + "/그림.png", art + "/글.png")
        try? demoPNG().write(to: URL(fileURLWithPath: png))
        try? Data("그림이 아니다".utf8).write(to: URL(fileURLWithPath: text))
        model.pickIcon(1)
        check("아이콘: 고르다 그만두면 그대로", model.spaces[1].icon == nil && model.iconError == nil)
        picked = text
        model.pickIcon(1)
        check("아이콘: PNG가 아니면 넣지 않고 알림", model.spaces[1].icon == nil && model.iconError?.contains("PNG") == true)
        picked = png
        model.pickIcon(1)
        let copy = model.spaces[1].icon ?? ""
        check("아이콘: 고르면 사본을 설정 폴더에 넣고 파일에 적음", copy.hasPrefix(config + "/icons/") && model.iconError == nil && fileText().contains("wsicon=") && w.workspaceList[1].icon == copy)
        try? FileManager.default.removeItem(atPath: png)
        check("아이콘: 원본을 지워도 그림이 남음", WorkspaceSwitch.picture(at: copy) != nil && FileManager.default.fileExists(atPath: copy))
        check("아이콘: 지금 공간이 아닌 것은 그대로", model.spaces[0].icon == nil)
        let iconWindow = MainWindowController(persists: false)
        await wait(0.3)
        check("아이콘: 다시 켜도 그대로", iconWindow.workspaceList.map(\.icon) == [nil, copy])
        iconWindow.window?.close()
        // 기본 아이콘 고르기: 이름만 파일에 적히고, 넣어 둔 그림의 사본은 치운다
        model.setBuiltin(1, "team")
        check("기본 아이콘: 고르면 파일에 이름이 적히고 넣어 둔 그림은 치움", model.spaces[1].builtin == "team" && model.spaces[1].icon == nil && fileText().contains("wsicon=team")
                  && !FileManager.default.fileExists(atPath: copy) && w.workspaceList[1].builtin == "team")
        check("기본 아이콘: 사이드바의 지금 공간 그림이 따라감", w.sidebar.debugSwitcherBuiltin == "team")
        model.setBuiltin(1, "nope")
        model.setBuiltin(1, "team")
        check("기본 아이콘: 모르는 이름과 같은 것을 다시 고르면 그대로", model.spaces[1].builtin == "team" && model.spaces[0].builtin == nil)
        let builtinWindow = MainWindowController(persists: false)
        check("기본 아이콘: 다시 켜도 그대로", builtinWindow.workspaceList.map(\.builtin) == [nil, "team"])
        builtinWindow.window?.close()
        model.setBuiltin(1, "day")
        check("기본 아이콘: 다른 것으로 바꿈", model.spaces[1].builtin == "day" && fileText().contains("wsicon=day") && !fileText().contains("wsicon=team"))
        model.resetIcon(1)
        check("기본 아이콘: 기본 그림으로 되돌리면 파일에서 빠짐", model.spaces[1].builtin == nil && !fileText().contains("wsicon="))
        model.setBuiltin(1, "star")
        try? demoPNG().write(to: URL(fileURLWithPath: png))
        model.setIcon(1, from: png)
        check("기본 아이콘: 그림 파일을 고르면 그 그림으로 바뀜", model.spaces[1].builtin == nil && model.spaces[1].icon == copy && FileManager.default.fileExists(atPath: copy))
        model.resetIcon(1)
        check("아이콘: 기본 그림으로 되돌리면 파일에서 빠지고 사본도 지움", model.spaces[1].icon == nil && !fileText().contains("wsicon=") && !FileManager.default.fileExists(atPath: copy))
        try? FileManager.default.removeItem(atPath: art)

        model.moveSpace(1, to: 0)
        check("순서 바꾸기: 옮기면 지금 공간은 같은 공간을 따라감", names() == ["정산", "기본"] && w.currentWorkspaceIndex == 0 && model.spaces.map(\.name) == names() && model.currentSpace == 0)
        check("순서 바꾸기: 사이드바 메뉴와 ⌃숫자가 그 순서", Array(w.sidebar.workspaceMenu().items.prefix(2)).map { "\($0.title)\($0.keyEquivalent)" } == ["정산1", "기본2"])
        check("순서 바꾸기: 파일에도 그 순서", (fileText().range(of: "workspace=정산")?.lowerBound ?? fileText().endIndex) < (fileText().range(of: "workspace=기본")?.lowerBound ?? fileText().startIndex))
        let again = MainWindowController(persists: false)
        await wait(0.4)
        check("순서 바꾸기·색: 다시 켜도 그대로", again.workspaceNames.map(\.0) == names() && again.workspaceNames.map(\.1) == w.workspaceNames.map(\.1) && again.currentWorkspaceIndex == 0)
        again.window?.close()
        model.dropSpaces(IndexSet(integer: 0), before: 2)
        check("순서 바꾸기: 끌어서 맨 아래로", names() == ["기본", "정산"] && w.currentWorkspaceIndex == 1)
        model.dropSpaces(IndexSet(integer: 1), before: 2)
        model.moveSpace(1, to: 5)
        check("순서 바꾸기: 제자리와 없는 자리는 그대로", names() == ["기본", "정산"])
        // 창 쪽에서 바꾼 것도 설정 창에 따라온다
        w.renameWorkspace(nil)
        w.sidebar.debugCommitRename("월말")
        check("설정의 작업 공간: 창에서 고친 이름이 따라옴", model.spaces.map(\.name) == ["기본", "월말"])
        let ask = w.confirmDelete
        w.confirmDelete = { _, _ in true }
        w.deleteWorkspace(nil)
        w.confirmDelete = ask
        await wait(0.3)
        check("설정의 작업 공간: 지우면 목록에서도 빠짐", model.spaces.map(\.name) == ["기본"] && names() == ["기본"])
        app.settings.close()
        app.settings.forget()
    }

    /// 칸 사이 나눔 자리: 끌면 저장되고, 다시 켜면 그 자리로 온다. 칸들을 새로 만들므로(화면 열기) 칸을 쥐고 있는 다른 시험 사이에 넣지 않는다
    static func splitChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        func near(_ a: [CGFloat], _ b: [CGFloat]) -> Bool { a.count == b.count && zip(a, b).allSatisfy { abs($0 - $1) < 0.01 } }
        func layout(_ l: PaneLayout) async {
            let item = NSMenuItem()
            item.tag = l.rawValue
            w.setLayout(item)
            await wait(0.3)
        }
        /// 저장한 파일로 "다시 켠" 창에 놓인 줄의 자리
        func reopened() async -> [CGFloat] {
            w.saveNow()
            let again = MainWindowController(persists: false)
            await wait(0.4)
            defer { again.window?.close() }
            return again.panes.debugSplitRatios
        }
        let before = w.panes.screen
        await layout(.twoH)
        check("나눔 자리: 처음에는 같은 크기", near(w.panes.debugSplitRatios, [0.5]) && w.panes.split == .even(.twoH))
        w.panes.debugDragSplit(0, to: 0.3)
        await wait(0.2)
        check("나눔 자리: 끌면 그 자리를 적고 잠깐 모아서 저장함", near([w.panes.split.x], [0.3]) && w.debugSavePending)
        check("나눔 자리: 다시 켜면 그 자리", near(await reopened(), [0.3]))
        w.panes.debugDragSplit(0, to: 0.02)
        await wait(0.2)
        check("나눔 자리: 끝에 너무 붙지 않음", w.panes.split.x >= SplitSpot.range.lowerBound - 0.01)

        await layout(.three)
        check("나눔 자리: 나누기를 바꾸면 같은 크기로", near(w.panes.debugSplitRatios, [0.5, 0.5]))
        let f3 = w.panes.debugPaneFrames
        check("세 칸: 왼쪽 하나 + 오른쪽 위아래 (칸 사이 8, 모서리 14)", f3.count == 3 && f3[0].height == w.panes.area.height
              && f3[1].minX - f3[0].maxX == Tok.gap && f3[2].minY - f3[1].maxY == Tok.gap && f3[1].minX == f3[2].minX
              && w.panes.panes[0].view.layer?.cornerRadius == Tok.rCard)
        w.panes.debugDragSplit(1, to: 0.8)
        w.panes.debugDragSplit(0, to: 0.2)
        await wait(0.2)
        check("나눔 자리: 세 칸의 두 줄을 다시 켜도 그대로", near(await reopened(), [0.2, 0.8]))
        w.panes.debugDragSplit(2, to: 0.6)
        await wait(0.2)
        check("나눔 자리: 두 틈이 만나는 곳을 끌면 두 줄이 함께 움직임", near(w.panes.debugSplitRatios, [0.6, 0.6]))

        await layout(.four)
        w.panes.debugDragSplit(0, to: 0.7)
        await wait(0.2)
        let f4 = w.panes.debugPaneFrames
        check("나눔 자리: 네 칸의 세로 줄은 위아래가 함께 움직임", near(w.panes.debugSplitRatios, [0.7, 0.5]) && f4.count == 4 && f4[0].maxX == f4[2].maxX)
        w.panes.debugDragSplit(1, to: 0.4)
        await wait(0.2)
        check("나눔 자리: 네 칸을 다시 켜도 그대로", near(await reopened(), [0.7, 0.4]))

        // 작업 공간마다 따로 기억한다
        let first = w.store.current
        w.newWorkspace(nil)
        await wait(0.3)
        w.sidebar.endWorkspaceRename(commit: true)
        w.panes.debugDragSplit(1, to: 0.6)
        await wait(0.2)
        w.switchWorkspace(first)
        await wait(0.4)
        let back = w.panes.debugSplitRatios
        w.switchWorkspace(w.store.count - 1)
        await wait(0.4)
        check("나눔 자리: 작업 공간마다 따로 기억함", near(back, [0.7, 0.4]) && near(w.panes.debugSplitRatios, [0.7, 0.6]))
        let ask = w.confirmDelete
        w.confirmDelete = { _, _ in true }
        w.deleteWorkspace(nil)
        w.confirmDelete = ask
        await wait(0.3)
        w.switchWorkspace(first)
        await wait(0.3)
        // 세 칸·네 칸을 만들며 생긴 여분의 칸을 남기지 않게, 처음 화면으로 되돌린다
        w.panes.show(before, keepHidden: true)
        await wait(0.3)
        check("나눔 자리: 시험 뒤 처음 화면으로", w.panes.screen == before)
    }

    static func sessionChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let config = configFolder
        check("저장: 시험은 임시 설정 폴더만 씀", config.hasPrefix(NSTemporaryDirectory()))
        check("저장: 보기 단계와 화면 나누기의 저장 번호가 겹치지 않고 그대로 돌아옴",
              Set(ViewStop.allCases.map(\.saved)).count == ViewStop.allCases.count && ViewStop.allCases.allSatisfy { ViewStop(saved: $0.saved) == $0 }
                  && PaneLayout.allCases.allSatisfy { PaneLayout(saved: $0.saved) == $0 } && PaneLayout.twoH.saved == 1 && ViewStop.list.saved == 0)
        let home = NSHomeDirectory()
        let kept = PanesController.usable(["/없는/폴더", home, "::computer", "C:\\Windows"], active: 2)
        check("복원: 없어진 폴더의 탭은 건너뛰고 지금 탭을 맞춤", kept.paths == [home, "/Volumes"] && kept.active == 1)
        check("복원: 열 탭이 하나도 없으면 홈", PanesController.usable(["/없는/폴더"], active: 0).paths == [home])

        // 최근 위치: 옮긴 폴더가 최근 것부터 남고 (같은 폴더는 한 번만), 세션 파일에 저장된다
        let visitor = w.panes.active
        for path in ["/usr", "/Library", "/usr"] {
            visitor.go(path)
            await wait(0.3)
        }
        check("최근 위치: 옮긴 폴더가 최근 것부터, 같은 폴더는 한 번만", Array(w.store.recent.prefix(2)) == ["/usr", "/Library"] && w.store.recent.filter { $0 == "/usr" }.count == 1)
        w.saveNow()
        let recentWindow = MainWindowController(persists: false)
        check("최근 위치: 다시 켜도 남고, 켜는 것만으로는 늘지 않음", recentWindow.store.recent == w.store.recent)
        recentWindow.window?.close()

        // 두 칸으로 나누고 칸마다 탭·정렬·보기를 다르게 한 뒤 저장한다
        let two = NSMenuItem()
        two.tag = PaneLayout.twoH.rawValue
        w.setLayout(two)
        await wait(0.3)
        let left = w.panes.panes[0], right = w.panes.panes[1]
        left.go("/Applications")
        left.newTab(path: home)
        left.setStop(.iconL)
        right.go("/Library")
        right.sort(by: .size)
        w.panes.setShowHidden(true)
        // 모으는 시간(1초)이 지나기 전에 본다
        check("저장: 화면이 바뀌면 잠깐 모아서 저장함", w.debugSavePending)
        await wait(0.5)
        w.saveNow()
        check("저장: 작업 공간 파일과 세션 파일이 생김", !w.debugSavePending && FileManager.default.fileExists(atPath: config + "/workspaces.txt") && FileManager.default.fileExists(atPath: config + "/session.txt"))
        let saved = w.panes.screen
        check("저장: 두 칸, 칸마다 탭·정렬·보기", saved.layout == .twoH && saved.showHidden && saved.panes.count >= 2
                  && saved.panes[0].tabs == ["/Applications", home] && saved.panes[0].active == 1 && saved.panes[0].stop == .iconL
                  && saved.panes[1].tabs == ["/Library"] && saved.panes[1].sort == SortOrder(key: .size, desc: true))

        // 앱을 다시 켠 것처럼: 저장한 파일로 새 창을 만든다 (파일에는 쓰지 않게)
        let again = MainWindowController(persists: false)
        await wait(0.6)
        check("복원: 다시 켜면 칸 나누기·탭·정렬·보기·숨김 항목 보기가 그대로", again.panes.screen == saved)
        check("복원: 지금 칸과 지금 탭도 그대로", again.panes.activeIndex == w.panes.activeIndex && again.panes.active.tab.path == w.panes.active.tab.path)
        check("복원: 작업 공간 이름은 '기본'", again.workspaceNames.map(\.0) == w.workspaceNames.map(\.0) && w.workspaceNames.first?.0 == "기본")
        check("복원: 돌아온 칸이 폴더를 읽음", (again.panes.panes[1].tab.listing?.count ?? 0) > 0 && again.panes.panes[1].showHidden)
        again.window?.close()

        // 모아서 저장: 기다리는 시간이 지나면 저절로 파일에 쓰인다
        MainWindowController.saveDelay = 0.2
        left.selectTab(0)
        await wait(0.6)
        let text = (try? String(contentsOfFile: config + "/workspaces.txt", encoding: .utf8)) ?? ""
        check("저장: 기다린 뒤 저절로 쓰임 (지금 탭이 바뀐 것까지)", !w.debugSavePending && text.contains("pane=active:0;") && text.contains("tab=/Applications"))
        MainWindowController.saveDelay = 1.0

        w.panes.setShowHidden(false)
        left.closeTab(1)
        left.setStop(.list)
        let one = NSMenuItem()
        one.tag = PaneLayout.one.rawValue
        w.setLayout(one)
        await wait(0.3)

        // 작업 공간마다 화면이 따로 남는다: 공간을 바꾸면 떠나는 공간에 지금 화면을 적고, 고른 공간의 화면을 연다
        w.debugAddWorkspace()
        let base = w.currentWorkspaceIndex, other = base == 0 ? 1 : 0
        w.setLayout(two)
        w.panes.panes[1].go("/System")
        w.panes.setShowHidden(true)
        await wait(0.3)
        let work = w.panes.screen
        w.switchWorkspace(other)
        await wait(0.4)
        check("작업 공간: 바꾸면 그 공간의 화면(한 칸)이 열림", w.currentWorkspaceIndex == other && w.panes.layout == .one && w.panes.panes.allSatisfy { $0.tab.path != "/System" })
        check("작업 공간: 숨김 항목 보기는 공간과 상관없이 그대로", w.showHidden && w.panes.active.showHidden)
        check("작업 공간: 바꾸면 바로 저장함", !w.debugSavePending && ((try? String(contentsOfFile: config + "/workspaces.txt", encoding: .utf8)) ?? "").components(separatedBy: "workspace=").count == 3)
        w.panes.active.go("/Library")
        w.panes.active.setStop(.compact)
        await wait(0.3)
        let play = w.panes.screen
        w.switchWorkspace(base)
        await wait(0.4)
        check("작업 공간: 돌아오면 떠날 때의 화면(두 칸, 칸마다 탭)", w.panes.screen == work)
        check("작업 공간: 사이드바의 작업 공간 이름이 따라감", w.sidebar.debugWorkspaceName == w.workspaceNames[base].0)

        // 다시 켠 것처럼: 지금 공간의 화면으로 열리고, 다른 공간의 화면도 파일에 남아 있다
        let reopened = MainWindowController(persists: false)
        await wait(0.5)
        check("작업 공간: 다시 켜면 마지막으로 있던 공간과 그 화면", reopened.currentWorkspaceIndex == base && reopened.panes.screen == work)
        reopened.switchWorkspace(other)
        await wait(0.4)
        check("작업 공간: 다시 켠 뒤에도 다른 공간의 화면이 남아 있음", reopened.panes.screen == play)
        reopened.window?.close()

        w.panes.setShowHidden(false)
        w.setLayout(one)
        w.debugRemoveLastWorkspace()
        await wait(0.3)

        // 작업 공간 만들기·이름 바꾸기·지우기
        func fileText() -> String { (try? String(contentsOfFile: config + "/workspaces.txt", encoding: .utf8)) ?? "" }
        func barTitles() -> [String] { NSApp.mainMenu?.items.first { $0.title == "작업 공간" }?.submenu?.items.map(\.title) ?? [] }
        let commands = ["새 작업 공간 만들기 (지금 화면으로)", "이름 바꾸기…", "이 작업 공간 지우기…"]
        check("작업 공간 메뉴: 공간들 아래에 만들기·이름 바꾸기·지우기 (사이드바와 메뉴 막대)",
              w.sidebar.workspaceMenu().items.map(\.title) == ["기본", ""] + commands && barTitles() == ["기본", "", "고정하기", ""] + commands)
        let remove = NSMenuItem(title: "", action: #selector(MainWindowController.deleteWorkspace(_:)), keyEquivalent: "")
        check("작업 공간: 하나뿐이면 지우기는 꺼짐", !w.validateMenuItem(remove))
        let here = w.panes.screen
        let folder = w.panes.active.tab.title
        w.newWorkspace(nil)
        await wait(0.3)
        // 탭·칸 나누기는 지금 화면 그대로, 정렬·보기는 설정의 기본 보기 (#177. 여기서는 처음 값)
        var started = here
        for i in started.panes.indices { (started.panes[i].sort, started.panes[i].stop, started.panes[i].tree) = (SortOrder(), .list, false) }
        check("새 작업 공간: 지금 화면 그대로 새 공간으로 옮김 (이름은 지금 폴더, 보기는 기본 보기)", w.workspaceNames.map(\.0) == ["기본", folder] && w.currentWorkspaceIndex == 1 && w.panes.screen == started)
        check("새 작업 공간: 이름 자리에서 바로 고칠 수 있음", w.sidebar.isRenamingWorkspace)
        w.sidebar.debugCommitRename("  월말 정산 ")
        check("이름 바꾸기: 고친 이름이 사이드바·메뉴 막대·파일에 남음", !w.sidebar.isRenamingWorkspace && w.sidebar.debugWorkspaceName == "월말 정산"
                  && barTitles() == ["기본", "월말 정산", "", "고정하기", ""] + commands && fileText().contains("workspace=월말 정산"))
        w.renameWorkspace(nil)
        w.sidebar.debugCommitRename("기본")
        check("이름 바꾸기: 다른 공간과 겹치면 번호를 붙임", w.workspaceNames.map(\.0) == ["기본", "기본 2"])
        w.renameWorkspace(nil)
        w.sidebar.debugCommitRename("   ")
        w.renameWorkspace(nil)
        w.sidebar.debugCancelRename()
        check("이름 바꾸기: 빈 이름과 Esc는 그대로 둠", w.workspaceNames.map(\.0) == ["기본", "기본 2"] && !w.sidebar.isRenamingWorkspace)
        w.panes.active.go("/Library")
        await wait(0.3)
        check("작업 공간: 둘이면 지우기가 켜짐", w.validateMenuItem(remove))
        var asked: [String] = []
        let ask = w.confirmDelete
        w.confirmDelete = { name, _ in asked.append(name); return false }
        w.deleteWorkspace(nil)
        check("지우기: 먼저 묻고, 취소하면 그대로", asked == ["기본 2"] && w.workspaceNames.count == 2 && w.currentWorkspaceIndex == 1)
        w.confirmDelete = { _, _ in true }
        w.deleteWorkspace(nil)
        await wait(0.4)
        check("지우기: 지우면 남은 공간의 화면이 열리고 파일에서도 빠짐", w.workspaceNames.map(\.0) == ["기본"] && w.currentWorkspaceIndex == 0 && w.panes.screen == here
                  && !fileText().contains("기본 2") && barTitles() == ["기본", "", "고정하기", ""] + commands)
        w.confirmDelete = ask

        // 고정하기 ⌃⌘T: 지금 작업 공간의 '고정한 곳'에 넣고 뺀다
        let pane = w.panes.active
        pane.go("/Library")
        await wait(0.4)
        pane.select(rows: [])
        let pin = NSApp.mainMenu?.items.first { $0.title == "작업 공간" }?.submenu?.items.first { $0.action == #selector(MainWindowController.togglePin(_:)) }
        check("고정하기: 메뉴 막대에 ⌃⌘T", pin?.keyEquivalent == "t" && pin?.keyEquivalentModifierMask == [.control, .command])
        check("고정하기: 고정한 것이 없으면 안내 줄", Array(w.sidebar.debugTitles.prefix(2)) == ["#pinned", SidebarViewController.pinHint.title])
        w.togglePin(nil)
        check("고정하기: 고른 것이 없으면 지금 폴더를 고정 (안내 줄 대신 그 줄)", Array(w.sidebar.debugTitles.prefix(3)) == ["#pinned", Fmt.displayName("/Library"), "#places"] && fileText().contains("wspin=dir\t"))
        check("고정하기: 알림", pane.toast.text == "‘\(Fmt.displayName("/Library"))’ 고정했어요")
        if let pin { check("고정하기: 고정돼 있으면 메뉴가 '고정 풀기'", w.validateMenuItem(pin) && pin.title == "고정 풀기") }
        pane.selectFirstRows(2)
        let picked = pane.selectedItems.map(\.path)
        check("고정하기: 우클릭 메뉴에도 있음", pane.contextMenu(row: 0)?.items.contains { $0.title == "고정하기" } == true)
        pane.selectFirstRows(2)
        w.togglePin(nil)
        check("고정하기: 고른 것들을 고정", w.sidebar.debugTitles.prefix(4).dropFirst().map { $0 } == [Fmt.displayName("/Library")] + picked.map(Fmt.displayName))
        let reopenedPins = MainWindowController(persists: false)
        check("고정하기: 다시 켜도 남음", Array(reopenedPins.sidebar.debugTitles.prefix(4)) == Array(w.sidebar.debugTitles.prefix(4)))
        reopenedPins.window?.close()
        check("고정 풀기: 사이드바 줄의 우클릭 메뉴", w.sidebar.debugMenuTitles(path: "/Library") == ["열기", "새 탭에서 열기", "", "이름 바꾸기…", "즐겨찾기에 두기", "고정 풀기"])
        // 고정한 줄: 이름 붙이기, 끌어 순서 바꾸기, 즐겨찾기로 옮기기
        let pinTitles = { Array(w.sidebar.debugTitles.dropFirst().prefix(3)) }
        let start = pinTitles()
        w.sidebar.beginPinRename(path: "/Library")
        check("고정한 줄: 우클릭 › 이름 바꾸기…로 그 줄에 입력 칸", w.sidebar.isRenamingRow)
        w.sidebar.debugCommitRowRename("자료실")
        check("고정한 줄: 이름을 붙이면 그 이름으로 보이고 파일에 적힘", pinTitles() == ["자료실"] + start.dropFirst() && fileText().contains("wspin=dir\t자료실\t/Library"))
        check("고정한 줄: 구역 안의 틈으로 끌면 순서가 바뀜", w.sidebar.debugDragPin(path: "/Library", toGap: 3) && pinTitles() == start.dropFirst() + ["자료실"])
        let reorderedPins = MainWindowController(persists: false)
        check("고정한 줄: 이름과 순서가 다시 켜도 남음", Array(reorderedPins.sidebar.debugTitles.dropFirst().prefix(3)) == pinTitles())
        reorderedPins.window?.close()
        check("고정한 줄: 즐겨찾기 구역으로는 끌어 옮기지 못함", !w.sidebar.debugDragPin(path: "/Library", toGap: 0, section: "favs") && pinTitles() == start.dropFirst() + ["자료실"])
        check("고정한 줄: 제자리에 놓으면 그대로", w.sidebar.debugDragPin(path: "/Library", toGap: 3) && pinTitles() == start.dropFirst() + ["자료실"])
        _ = w.sidebar.debugDragPin(path: "/Library", toGap: 0)
        w.sidebar.beginPinRename(path: "/Library")
        w.sidebar.debugCommitRowRename("")
        check("고정한 줄: 이름을 비우면 원래 이름으로, 맨 위로 끌면 처음 순서로", pinTitles() == start)
        let favFile = { (try? String(contentsOfFile: config + "/favorites.txt", encoding: .utf8)) ?? "" }
        let favBefore = favFile()
        w.sidebar.beginPinRename(path: picked[1])
        w.sidebar.debugCommitRowRename("옮길 것")
        w.editPin(.toFavorites(picked[1]))
        check("고정한 줄: 즐겨찾기로 옮기면 고정에서 빠지고 즐겨찾기에 그 이름으로 들어감", !fileText().contains(picked[1]) && favFile().contains("옮길 것\t" + picked[1])
              && w.sidebar.debugTitles.contains("옮길 것") && pane.toast.text == "‘옮길 것’ 즐겨찾기에 두었어요")
        // 뒤의 시험이 처음 모습을 보게 되돌린다: 즐겨찾기에서 빼고 다시 고정한다
        w.removeFavorite(picked[1])
        // 즐겨찾기 파일이 없었으면 다시 없앤다 (임시 설정 폴더의 것. 뒤의 시험이 "파일이 없을 때"를 본다)
        if favBefore.isEmpty { try? FileManager.default.removeItem(atPath: config + "/favorites.txt") }
        w.togglePins([(picked[1], MainWindowController.isFolder(picked[1]))])
        check("고정한 줄: 되돌림 (준비)", pinTitles() == start)
        // 사이드바 키: F2 이름 바꾸기, ⌘⌫ 치우기 (우클릭 메뉴의 같은 줄을 부른다)
        check("사이드바 키: F2로 고정한 줄의 이름 칸이 열림", w.sidebar.debugRowKey(.rename, path: "/Library", section: "pinned") && w.sidebar.isRenamingRow)
        w.sidebar.debugCommitRowRename("")
        check("사이드바 키: ⌘⌫로 고정 풀기", w.sidebar.debugRowKey(.remove, path: picked[1], section: "pinned") && !fileText().contains(picked[1]))
        w.togglePins([(picked[1], MainWindowController.isFolder(picked[1]))])
        check("사이드바 키: 위치 구역의 줄은 치우지도 이름을 고치지도 않음", !w.sidebar.debugRowKey(.remove, path: "/", section: "places") && !w.sidebar.debugRowKey(.rename, path: "/", section: "places") && !w.sidebar.isRenamingRow)
        let keyFavBefore = favFile()
        check("사이드바 키: 즐겨찾기 넣기 (준비)", w.addFavorites([(picked[0], MainWindowController.isFolder(picked[0]))]) && favFile().contains(picked[0]))
        check("사이드바 키: F2로 즐겨찾기 줄의 이름 칸이 열림", w.sidebar.debugRowKey(.rename, path: picked[0], section: "favs") && w.sidebar.isRenamingRow)
        w.sidebar.debugCommitRowRename("")
        check("사이드바 키: ⌘⌫로 즐겨찾기에서 빼기 (고정한 곳의 같은 폴더는 그대로)", w.sidebar.debugRowKey(.remove, path: picked[0], section: "favs") && !favFile().contains(picked[0]) && fileText().contains(picked[0]))
        if keyFavBefore.isEmpty { try? FileManager.default.removeItem(atPath: config + "/favorites.txt") }
        check("사이드바 키: 되돌림 (준비)", pinTitles() == start)
        check("사이드바 키: 글자를 치면 그 이름의 줄로 (줄의 보이는 이름을 알려 줌)", w.sidebar.debugTypeName(path: "/Library", section: "pinned") == start.first && start.first?.isEmpty == false)
        w.togglePin(nil)
        check("고정 풀기: 고른 것이 모두 고정돼 있으면 푼다", Array(w.sidebar.debugTitles.prefix(3)) == ["#pinned", Fmt.displayName("/Library"), "#places"])
        w.sidebar.onUnpin?("/Library")
        check("고정 풀기: 다 풀면 안내 줄이 돌아오고 파일에서도 빠짐", Array(w.sidebar.debugTitles.prefix(2)) == ["#pinned", SidebarViewController.pinHint.title] && !fileText().contains("wspin="))
        pane.select(rows: [])
        pane.go(home)
        await wait(0.4)

        // 닫은 탭 다시 열기 ⇧⌘T: 이 칸에서 닫은 탭을 최근 것부터, 있던 자리에
        let reopen = NSApp.mainMenu?.items.first { $0.title == "파일" }?.submenu?.items.first { $0.action == #selector(MainWindowController.reopenClosedTab(_:)) }
        check("닫은 탭 다시 열기: 메뉴 막대에 ⇧⌘T", reopen?.keyEquivalent == "t" && reopen?.keyEquivalentModifierMask == [.command, .shift])
        let fresh = MainWindowController(persists: false)
        if let reopen { check("닫은 탭 다시 열기: 닫은 탭이 없으면 꺼짐", !fresh.validateMenuItem(reopen)) }
        fresh.window?.close()
        pane.newTab(path: "/Applications")
        pane.go("/Library")
        pane.setStop(.compact)
        pane.newTab(path: "/System")
        await wait(0.4)
        check("닫은 탭 다시 열기: 준비 (홈, 라이브러리, 시스템)", pane.tabs.map(\.path) == [home, "/Library", "/System"])
        pane.closeTab(1)
        pane.closeTab(1)
        check("닫은 탭 다시 열기: 둘을 닫음", pane.tabs.map(\.path) == [home])
        if let reopen { check("닫은 탭 다시 열기: 닫은 탭이 있으면 켜짐", w.validateMenuItem(reopen)) }
        w.reopenClosedTab(nil)
        await wait(0.4)
        check("닫은 탭 다시 열기: 마지막에 닫은 것부터", pane.tabs.map(\.path) == [home, "/System"] && pane.current == 1 && (pane.tab.listing?.count ?? 0) > 0)
        w.reopenClosedTab(nil)
        await wait(0.4)
        check("닫은 탭 다시 열기: 있던 자리에, 보기와 방문 기록까지", pane.tabs.map(\.path) == [home, "/Library", "/System"] && pane.current == 1
                  && pane.tab.stop == .compact && pane.tab.back == ["/Applications"] && (pane.tab.listing?.count ?? 0) > 0)
        check("닫은 탭 다시 열기: 다 열면 다시 꺼짐", !pane.canReopenTab)
        pane.closeTab(2)
        pane.closeTab(1)
        await wait(0.3)

        // 즐겨찾기 넣고 빼기 (임시 설정 폴더의 favorites.txt에만 쓴다)
        func favText() -> String { (try? String(contentsOfFile: config + "/favorites.txt", encoding: .utf8)) ?? "" }
        func favTitles() -> [String] {
            let t = w.sidebar.debugTitles
            guard let a = t.firstIndex(of: "#favs") else { return [] }
            return Array(t[(a + 1)...].prefix { !$0.hasPrefix("#") })
        }
        let defaults = favTitles()
        check("즐겨찾기: 파일이 없으면 맥의 기본 폴더들", defaults.first == "홈" && defaults.count >= 5 && favText().isEmpty)
        check("즐겨찾기: 파일 메뉴와 목록 우클릭에 '즐겨찾기에 추가'",
              NSApp.mainMenu?.items.first { $0.title == "파일" }?.submenu?.items.contains { $0.action == #selector(MainWindowController.addFavorite(_:)) } == true
                  && pane.contextMenu(row: nil)?.items.contains { $0.title == "즐겨찾기에 추가" } == true)
        pane.go("/Library")
        await wait(0.4)
        pane.select(rows: [])
        w.addFavorite(nil)
        check("즐겨찾기에 추가: 고른 것이 없으면 지금 폴더, 보이던 기본 폴더들도 그대로 남음", favTitles() == defaults + [Fmt.displayName("/Library")]
                  && favText().components(separatedBy: "\nitem\t").count == defaults.count + 2 && favText().contains("\t/Library\tdir"))
        check("즐겨찾기에 추가: 알림", pane.toast.text == "‘\(Fmt.displayName("/Library"))’ 즐겨찾기에 넣었어요")
        w.addFavorite(nil)
        check("즐겨찾기에 추가: 이미 있으면 그대로", favTitles().count == defaults.count + 1 && pane.toast.text == "이미 즐겨찾기에 있어요")
        check("즐겨찾기: 구역에 끌어 놓으면 넣음 (압축 파일 안은 안 됨)", w.sidebar.debugDragOverFavorites(["/System"]) && !w.sidebar.debugDragOverFavorites([])
                  && w.sidebar.debugDropOnFavorites(["/System", "/System/Library/CoreServices/Finder.app"]) && favTitles().count == defaults.count + 3
                  && favText().contains("\t/System\tdir") && favText().contains("Finder.app\tfile"))
        let reopenedFavs = MainWindowController(persists: false)
        // 즐겨찾기 구역을 맞춰 본다 (폴더 트리는 창마다 그 창의 폴더를 따라 펼쳐 다를 수 있다)
        check("즐겨찾기: 다시 켜도 남음", !reopenedFavs.sidebar.debugFavorites.isEmpty && reopenedFavs.sidebar.debugFavorites == w.sidebar.debugFavorites)
        reopenedFavs.window?.close()
        check("즐겨찾기에서 빼기: 사이드바 줄의 우클릭 메뉴", w.sidebar.debugMenuTitles(path: "/System") == ["열기", "새 탭에서 열기", "", "이름 바꾸기…", "즐겨찾기에서 빼기"])
        w.sidebar.onRemoveFavorite?("/System")
        w.sidebar.onRemoveFavorite?(home + "/Desktop")
        check("즐겨찾기에서 빼기: 사이드바와 파일에서 빠짐 (기본 폴더도 뺄 수 있음)", favTitles().count == defaults.count + 1 && !favTitles().contains(Fmt.displayName(home + "/Desktop"))
                  && !favText().contains("\t/System\tdir") && !favText().contains("/Desktop\t"))
        for path in w.sidebar.favoritePaths { w.sidebar.onRemoveFavorite?(path) }
        check("즐겨찾기: 다 빼도 기본 폴더들이 되살아나지 않음", favTitles().isEmpty && w.sidebar.debugTitles.contains("#favs"))
        // 다음 시험을 위해 처음 모습으로 (파일이 없는 상태)
        try? FileManager.default.removeItem(atPath: config + "/favorites.txt")
        w.debugReloadSidebar()
        check("즐겨찾기: 파일을 지우면 다시 기본 폴더들", favTitles() == defaults)
        pane.go(home)
        await wait(0.4)
    }

    /// 목록 보기의 열: 끌어 바꾼 너비를 작업 공간이 칸마다 기억하고, 좁은 칸에서는 종류 → 크기 → 날짜 차례로 숨긴다
    static func columnChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let d = ColWidths()
        check("좁은 칸: 기본 너비에서 560보다 좁으면 종류를 숨김", d.hidden(avail: 560).isEmpty && d.hidden(avail: 559) == ["kind"])
        check("좁은 칸: 더 좁으면 크기, 그다음 날짜", d.hidden(avail: 356) == ["kind"] && d.hidden(avail: 355) == ["kind", "size"] && d.hidden(avail: 280) == ["kind", "size"] && d.hidden(avail: 279) == ["kind", "size", "date"])
        check("좁은 칸: 열을 넓혀 두었으면 더 일찍 숨김", ColWidths(date: 200, kind: 152, size: 76).hidden(avail: 600) == ["kind"])

        let p = w.panes.active
        let before = p.tab.stop
        p.setStop(.list)
        await wait(0.2)
        check("열 너비: 고친 적이 없으면 적지 않음 (기본 너비)", p.screen.cols == nil && p.debugColumnWidth("date") == Tok.dateColW)
        p.debugDragColumn("date", to: 170)
        p.debugDragColumn("size", to: 96)
        await wait(0.2)
        check("열 너비: 끌어 바꾸면 그 칸이 기억함 (다른 열은 그대로)", p.screen.cols == ColWidths(date: 170, kind: Tok.kindColW, size: 96))
        w.saveNow()
        let saved = w.store.screen(w.store.current)?.panes.first?.cols
        check("열 너비: 작업 공간에 적힘", saved == ColWidths(date: 170, kind: Tok.kindColW, size: 96))
        let again = MainWindowController(persists: false)
        await wait(0.4)
        let ap = again.panes.active
        check("열 너비: 다시 켜도 그대로", ap.screen.cols == saved && ap.debugColumnWidth("date") == 170 && ap.debugColumnWidth("size") == 96 && ap.debugColumnWidth("kind") == Tok.kindColW)
        again.window?.close()
        // 형식에서 날짜 너비 140은 '알아서'라는 뜻: 꼭 그 값으로 끌어도 기본으로 돌아가지 않는다
        p.debugDragColumn("date", to: 140)
        await wait(0.1)
        w.saveNow()
        check("열 너비: 날짜를 꼭 140으로 두어도 기본으로 돌아가지 않음", w.store.screen(w.store.current)?.panes.first?.cols?.date == 139)
        p.debugDragColumn("date", to: Tok.dateColW)
        p.debugDragColumn("size", to: Tok.sizeColW)
        await wait(0.1)
        w.saveNow()

        // 좁은 칸 (Windows 설정 › 화면 › 좁은 칸, 세션의 widecols): 처음엔 옆으로 밀어 보기, 끄면 뒤쪽 열 숨기기
        check("좁은 칸: 처음엔 옆으로 밀어 보기 (Windows의 기본)", w.store.side(.wideCols) && w.panes.wideCols && p.wideCols)
        let layout = w.panes.layout
        w.panes.setLayout(.twoH)
        await wait(0.3)
        // 폴더를 연 첫 칸이 그대로 남아 반쪽 폭이 된다
        let narrow = p
        check("좁은 칸: 두 칸으로 나눠도 첫 칸은 그대로", w.panes.panes.contains { $0 === p } && p.tab.stop == .list)
        narrow.debugDragColumn("date", to: 300)
        await wait(0.3)
        check("좁은 칸 › 가로 스크롤: 열을 숨기지 않고 이름 열 폭을 남겨 옆으로 넘침",
              narrow.debugHiddenColumns.isEmpty && narrow.debugNameWidth >= Tok.nameScrollMin - 0.5 && narrow.debugListOverflows)
        w.setSide(.wideCols, false)
        await wait(0.3)
        check("좁은 칸 › 열 숨기기: 모든 칸이 따르고, 뒤쪽 열을 숨겨 넘치지 않음",
              w.panes.panes.allSatisfy { !$0.wideCols } && narrow.debugHiddenColumns.contains("kind") && !narrow.debugListOverflows)
        check("좁은 칸: 세션 파일에 widecols=0", ((try? String(contentsOfFile: SelfTest.configFolder + "/session.txt", encoding: .utf8)) ?? "").contains("widecols=0\n"))
        w.setSide(.wideCols, true)
        narrow.debugDragColumn("date", to: Tok.dateColW)
        await wait(0.1)
        check("좁은 칸: 다시 켜면 숨긴 열이 돌아옴", narrow.wideCols && narrow.debugHiddenColumns.isEmpty)
        w.panes.setLayout(layout)
        await wait(0.2)
        w.saveNow()
        p.setStop(before)
        await wait(0.2)
    }

    /// 기본 보기 (#177, Windows와 같은 defsort·defview)와 트리 저장 (보기 번호 6): 설정, 새 칸, 새 Workspace, 모든 칸에 적용
    static func defaultViewChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let config = SelfTest.configFolder
        func session() -> String { (try? String(contentsOfFile: config + "/session.txt", encoding: .utf8)) ?? "" }
        // 저장 번호: 트리는 6, 아이콘 단계에서는 그 단계의 번호
        check("트리 저장 번호: 목록에 트리를 켠 것은 6, 읽으면 목록 + 트리",
              PaneLook(stop: .list, tree: true).savedView == 6 && PaneLook(stop: .compact, tree: true).savedView == 6
                  && PaneLook(stop: .iconM, tree: true).savedView == ViewStop.iconM.saved && PaneLook(sort: SortOrder(), savedView: 6) == PaneLook(stop: .list, tree: true)
                  && PaneLook(sort: SortOrder(), savedView: 5) == PaneLook(stop: .compact))

        let p = w.panes.active
        let start = p.look
        p.setStop(.list)
        if p.tab.tree { p.toggleTree() }
        p.toggleTree()
        await wait(0.3)
        w.saveNow()
        check("트리 저장: 트리를 켜면 칸의 보기로 저장됨", w.store.screen(w.store.current)?.panes[w.panes.activeIndex].tree == true)
        let again = MainWindowController(persists: false)
        await wait(0.5)
        check("트리 저장: 다시 켜도 트리", again.panes.active.tab.tree && again.panes.active.tab.treeActive)
        again.window?.close()
        p.newTab(path: NSHomeDirectory())
        check("트리 저장: 새 탭도 그 칸의 트리를 이어받음", p.tab.tree)
        p.closeTab(p.current)
        p.toggleTree()
        await wait(0.3)

        check("기본 보기: 처음엔 이름 오름차순·분류 없음·목록", w.store.defaultView == PaneLook() && w.panes.defaultLook == PaneLook())
        let def = PaneLook(sort: SortOrder(key: .size, desc: true, group: .kind), stop: .list, tree: true)
        w.sideDesk.setDefaultView(def)
        check("기본 보기: 바꾸면 바로 Windows와 같은 줄로 저장됨", w.store.defaultView == def && w.panes.defaultLook == def
                  && session().contains("defsort=\(def.sort.code),1\n") && session().contains("defview=6\n"))
        check("기본 보기: 바꿔도 칸들은 그대로", w.panes.panes.allSatisfy { $0.look != def })
        check("기본 보기: 보이는 이름", PaneLook.sortName(def.sort) == "크기 내림차순" && PaneLook.groupName(def.sort.group) == "종류" && def.viewName == "트리")

        // 설정 창의 줄: 지금 값을 읽고, 기준을 바꾸면 차례는 그 기준의 처음 차례로
        let model = SettingsModel(indexAtStartup: false, save: { _ in true }, onChange: { _ in }, places: SearchPlaces(icloud: { false }, setICloud: { _ in true }, folders: { [] },
                                  add: { _ in true }, remove: { _ in true }, pick: { [] }), onPlaces: {}, side: w.sideDesk)
        check("설정: 기본 보기 줄이 지금 값을 읽음", model.defKey == .size && model.defDesc && model.defGroup == .kind && model.defView == ViewStop.allCases.count)
        model.defKey = .name
        check("설정: 기준을 바꾸면 차례는 그 기준의 처음 차례 (이름은 오름차순)", w.store.defaultView.sort == SortOrder(key: .name, desc: false, group: .kind))
        model.defKey = .modified
        model.defView = ViewStop.iconM.rawValue
        check("설정: 보기 형태를 고르면 저장됨 (수정한 날짜는 내림차순)", w.store.defaultView == PaneLook(sort: SortOrder(key: .modified, desc: true, group: .kind), stop: .iconM))
        model.defView = ViewStop.allCases.count
        model.defKey = .size
        check("설정: 트리로 돌려 둠", w.store.defaultView == def)

        // 저장된 값도 이어받을 칸도 없는 칸은 기본 보기로 연다
        let here = w.panes.screen
        w.panes.show(ScreenState(layout: .twoH, active: 0, showHidden: here.showHidden, panes: [PaneScreen(tabs: [NSHomeDirectory()], active: 0)]))
        await wait(0.3)
        check("새 칸: 저장된 칸은 제 보기, 모자라 채운 칸은 기본 보기", w.panes.panes[0].look == PaneLook() && w.panes.panes[1].look == def)
        w.panes.show(here)
        await wait(0.3)

        // 새 Workspace: 탭·칸 나누기는 가져가고 정렬·보기는 기본 보기로
        let base = w.currentWorkspaceIndex
        w.panes.active.sort(by: .name)
        w.panes.active.setStop(.compact)
        await wait(0.2)
        let before = w.panes.screen
        w.newWorkspace(nil)
        w.sidebar.debugCancelRename()
        await wait(0.3)
        let made = w.panes.screen
        check("새 작업 공간: 탭과 칸 나누기는 그대로", made.layout == before.layout && made.panes.map(\.tabs) == before.panes.map(\.tabs) && made.panes.map(\.active) == before.panes.map(\.active))
        check("새 작업 공간: 모든 칸이 기본 보기로 시작", w.panes.panes.allSatisfy { $0.look == def } && w.store.screen(w.currentWorkspaceIndex)?.panes.allSatisfy { $0.sort == def.sort && $0.tree } == true)
        check("새 작업 공간: 떠난 공간은 제 보기 그대로", w.store.screen(base)?.panes.map(\.stop) == before.panes.map(\.stop))

        // 모든 칸에 적용: 먼저 묻고, 그만두면 그대로
        let ask = w.confirmApplyView
        var asked: [PaneLook] = []
        w.confirmApplyView = { asked.append($0); return false }
        w.switchWorkspace(base)
        await wait(0.4)
        let kept = w.panes.screen
        check("모든 칸에 적용: 묻고, 그만두면 아무것도 바꾸지 않음", w.applyDefaultViewEverywhere() == nil && asked == [def] && w.panes.screen == kept)
        w.confirmApplyView = { _ in true }
        check("모든 칸에 적용: 바뀐 칸이 있으면 알림", w.applyDefaultViewEverywhere() == true && w.panes.active.toast.text == "모든 작업 공간의 칸에 기본 보기를 걸었어요")
        await wait(0.3)
        check("모든 칸에 적용: 지금 화면의 모든 칸(접은 칸 포함)이 기본 보기, 탭은 그대로",
              w.panes.panes.allSatisfy { $0.look == def } && w.panes.screen.panes.map(\.tabs) == kept.panes.map(\.tabs))
        let spaces = (0..<w.store.count).compactMap { w.store.screen($0) }
        check("모든 칸에 적용: 다른 작업 공간에 저장된 칸까지", spaces.count == w.store.count && spaces.allSatisfy { $0.panes.allSatisfy { $0.sort == def.sort && $0.tree } })
        let reopened = MainWindowController(persists: false)
        await wait(0.5)
        check("모든 칸에 적용: 다시 켜도 그대로", reopened.panes.panes.allSatisfy { $0.look == def } && reopened.store.defaultView == def)
        reopened.window?.close()
        check("모든 칸에 적용: 이미 모두 같으면 그렇다고 알림", w.applyDefaultViewEverywhere() == false && w.panes.active.toast.text == "이미 모든 칸이 기본 보기예요")
        w.confirmApplyView = ask

        // 되돌려 둔다: 기본 보기는 처음 값, 칸들은 처음 보기, 만든 공간은 지운다
        w.switchWorkspace(w.store.count - 1)
        await wait(0.3)
        w.debugRemoveLastWorkspace()
        await wait(0.3)
        w.sideDesk.setDefaultView(PaneLook())
        w.panes.setLookEverywhere(start)
        await wait(0.3)
        w.saveNow()
        check("기본 보기: 처음 값으로 돌려 둠", w.store.defaultView == PaneLook() && session().contains("defview=0\n"))
    }

    /// 회전판 위의 스크롤: 진짜 스크롤처럼 창에 사건을 넘겨 회전판까지 가는지, 몇 칸 가는지 본다
    static func carouselScrollChecks(_ w: MainWindowController, check: (String, Bool) -> Void) {
        let wheel = w.sidebar.carousel
        // 둘뿐이면 이전과 다음이 같은 공간이라 방향을 볼 수 없다: 하나 더 두고 끝나면 지운다
        w.debugAddWorkspace()
        let n = w.store.count, start = w.currentWorkspaceIndex
        defer { w.switchWorkspace(start); w.debugRemoveLastWorkspace() }
        guard let win = w.window, let tall = NSScreen.screens.first?.frame.height, n >= 3 else { return check("회전판 스크롤: 준비 (공간 \(n)개)", false) }
        let at = wheel.convert(NSPoint(x: wheel.bounds.midX, y: wheel.bounds.midY), to: nil)
        /// 스크롤 한 조각. phase는 손가락(1 시작, 2 움직임, 4 뗌), glide는 손을 뗀 뒤의 관성(1 시작, 2 움직임, 3 끝). 마우스 휠은 둘 다 0
        func send(dx: Int32 = 0, dy: Int32 = 0, smooth: Bool = true, phase: Int64 = 0, glide: Int64 = 0) {
            guard let cg = CGEvent(scrollWheelEvent2Source: nil, units: smooth ? .pixel : .line, wheelCount: 2, wheel1: dy, wheel2: dx, wheel3: 0) else { return }
            // 창이 적히지 않은 사건은 화면 자리를 창 자리로 읽는다: 창 자리를 그대로 넣는다 (위아래만 뒤집는다)
            cg.location = CGPoint(x: at.x, y: tall - at.y)
            cg.setIntegerValueField(.scrollWheelEventScrollPhase, value: phase)
            cg.setIntegerValueField(.scrollWheelEventMomentumPhase, value: glide)
            if let e = NSEvent(cgEvent: cg) { win.sendEvent(e) }
        }
        /// 트랙패드로 한 번 쓸기: 손가락 여섯 조각, 뗀 뒤 관성 여섯 조각
        func swipe(dx: Int32 = 0, dy: Int32 = 0) {
            for i in 0..<6 { send(dx: dx, dy: dy, phase: i == 0 ? 1 : 2) }
            send(phase: 4)
            for i in 0..<6 { send(dx: dx, dy: dy, glide: i == 0 ? 1 : 2) }
            send(glide: 3)
        }
        func went(_ by: Int) -> Bool { w.currentWorkspaceIndex == (start + by + n) % n }
        wheel.debugNoMotion = true
        defer { wheel.debugNoMotion = false }

        send(dy: -1, smooth: false)
        check("회전판 스크롤: 마우스 휠을 아래로 한 번이면 다음 공간", went(1))
        send(dy: 1, smooth: false)
        check("회전판 스크롤: 마우스 휠을 위로 한 번이면 이전 공간", went(0))
        swipe(dy: -30)
        check("회전판 스크롤: 트랙패드로 한 번 쓸면 다음 공간 (관성까지 한 칸만)", went(1))
        swipe(dy: 30)
        check("회전판 스크롤: 트랙패드로 반대로 쓸면 이전 공간", went(0))
        swipe(dx: -30)
        check("회전판 스크롤: 트랙패드로 옆으로 쓸어도 다음 공간", went(1))
        swipe(dx: 30, dy: 4)
        check("회전판 스크롤: 옆으로 쓸 때 조금 비스듬해도 옆으로 본다", went(0))
        swipe(dy: -1)
        check("회전판 스크롤: 살짝 스친 것은 넘기지 않음", went(0))

        // 휠을 부드럽게 바꿔 주는 마우스 프로그램: 시작·끝 표시 없이 잘게 온다. 시간을 정해 넣어 본다
        var step = ScrollStep()
        /// from초부터 1/60초마다 조각 count개. 넘어간 칸들
        func roll(_ dy: CGFloat, count: Int, from: TimeInterval) -> [Int] {
            (0..<count).map { step.take(dx: 0, dy: dy, smooth: true, phase: [], glide: [], at: from + Double($0) / 60) }.filter { $0 != 0 }
        }
        check("회전판 스크롤: 부드러운 휠 한 번(0.3초)은 한 칸", roll(-8, count: 18, from: 10) == [1])
        check("회전판 스크롤: 부드러운 휠을 다시 굴리면 또 한 칸", roll(8, count: 18, from: 11) == [-1])
        check("회전판 스크롤: 부드러운 휠을 계속 굴리면(1초) 천천히 이어 감", (2...3).contains(roll(-8, count: 60, from: 12).count))
        // 다른 곳에서 시작한 쓸기의 뒷부분만 오면 넘기지 않는다
        check("회전판 스크롤: 시작을 보지 못한 쓸기는 세지 않음", step.take(dx: 0, dy: -90, smooth: true, phase: .changed, glide: [], at: 20) == 0)
    }

    /// 사이드바 너비: 끌어 바꾸면 세션에 적고(Windows와 같은 sidew), 다시 켜면 그 너비로. 작업 공간과는 상관없다
    /// Workspace 보기 셋 (Windows와 같은 설정 spaces=·rail=): 레일(사이드바 안 왼쪽 줄, 칸 쪽 변), 목록, 회전판과 공간 메뉴
    static func workspaceViewChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let config = SelfTest.configFolder
        func sessionText() -> String { (try? String(contentsOfFile: config + "/session.txt", encoding: .utf8)) ?? "" }
        func names() -> [String] { w.workspaceNames.map(\.0) }
        let rail = w.rail
        check("작업 공간 보기: 레일, 왼쪽 (firstRunChecks가 맞춰 둔 것)", w.spaceView == .rail && w.railEdge == .left)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        let head = w.sidebar.debugHeader
        check("레일: 유리 사이드바 안 왼쪽 줄 (작업 막대 아래, 폭 BAR_W)",
              rail.superview === w.sidebar.view && rail.frame.minX == 0 && abs(rail.frame.width - Tok.barW) < 0.5 && abs(w.sidebar.view.bounds.height - rail.frame.height - Tok.bar) < 0.5)
        check("레일: 머리는 이름만이고 레일 오른쪽에서 시작", head.plain && !head.wheel && abs(head.left - (Tok.barW + Tok.spS)) < 0.5)
        check("레일: 사이드바가 넓어진 뒤에도 줄이 목록 너비를 채움 (안내 글이 잘리지 않음)", w.sidebar.debugCellsFill)
        check("레일: 사이드바 너비는 패널 너비 + 레일", abs(w.split.splitViewItems[0].viewController.view.frame.width - w.debugSidebarWidth - Tok.barW) < 1)

        let base = w.currentWorkspaceIndex
        w.debugAddWorkspace()
        w.debugAddWorkspace()
        let n = w.store.count
        let g = rail.geom
        check("레일: 공간마다 아이콘, 끝에 + (공용 자리 계산)", g.spaces.count == n && g.spaces.map(\.0) == Array(0..<n)
              && abs(g.spaces[0].1.width - Tok.railItem) < 0.5 && abs(g.spaces[1].1.minY - g.spaces[0].1.minY - Tok.railPitch) < 0.5 && g.add.minY > g.spaces[n - 1].1.maxY)
        rail.debugPress(.space(n - 1))
        await wait(0.2)
        check("레일: 다른 공간을 누르면 그리로", w.currentWorkspaceIndex == n - 1 && rail.current == n - 1)
        rail.debugPress(.space(base))
        await wait(0.2)

        // 끌어 순서 바꾸기 (Windows와 같은 계산: 끄는 아이콘이 빠진 자리를 나머지가 당겨 채우고, 카드 가운데가 지난 아이콘 뒤에 빈자리가 난다)
        let before = names()
        let moved = rail.debugDrag(0, by: Tok.railPitch * 0.8)
        check("레일: 끌면 순서가 바뀜 (공용 계산 strip_plan)", moved && names() == [before[1], before[0]] + before.dropFirst(2) && names()[w.currentWorkspaceIndex] == before[base])
        _ = rail.debugDrag(1, by: -Tok.railPitch * 1.2)
        check("레일: 되돌려 끌면 제자리", names() == before && w.currentWorkspaceIndex == base)
        check("레일: 맨 앞을 위로 끌면 그대로 (띠 안으로 묶는다)", !rail.debugDrag(0, by: -Tok.railPitch) && names() == before)
        check("레일: 끝으로 끌면 맨 뒤로", rail.debugDrag(0, by: Tok.railPitch * CGFloat(n)) && names() == Array(before.dropFirst()) + [before[0]])
        _ = rail.debugDrag(n - 1, by: -Tok.railPitch * CGFloat(n))
        check("레일: 맨 앞으로 되돌림", names() == before && w.currentWorkspaceIndex == base)

        // 파일 놓기: 지금 공간 아이콘에만
        let folder = NSTemporaryDirectory() + "rail-pin-\(UUID().uuidString)"
        try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        let cur = rail.geom.spaces.first { $0.0 == w.currentWorkspaceIndex }!.1
        let other = rail.geom.spaces.first { $0.0 != w.currentWorkspaceIndex }!.1
        check("레일 놓기: 다른 공간 아이콘에는 놓지 못함", !rail.debugDragOver([folder], at: NSPoint(x: other.midX, y: other.midY)) && !rail.debugDropLit)
        check("레일 놓기: 지금 공간 아이콘 위면 강조", rail.debugDragOver([folder], at: NSPoint(x: cur.midX, y: cur.midY)) && rail.debugDropLit)
        check("레일 놓기: 놓으면 지금 공간에 고정", rail.debugDrop([folder], at: NSPoint(x: cur.midX, y: cur.midY)) && w.store.isPinned(folder) && !rail.debugDropLit)
        w.togglePins([(folder, true)])
        try? FileManager.default.removeItem(atPath: folder)

        // 공간 메뉴 (Windows show_rail_menu와 같은 줄)
        let mine = w.spaceMenu(w.currentWorkspaceIndex)?.items.map(\.title) ?? []
        check("공간 메뉴: 지금 공간은 이름 바꾸기·색·아이콘·지우기 (레일은 옮기기 없음)", mine == ["이름 바꾸기", "색", "아이콘", "", "이 작업 공간 지우기…"])
        let otherIndex = (w.currentWorkspaceIndex + 1) % n
        let menu = w.spaceMenu(otherIndex)
        check("공간 메뉴: 다른 공간은 그리로 바꾸기가 먼저", menu?.items.first?.title == "이 작업 공간으로 바꾸기")
        let colors = menu?.item(withTitle: "색")?.submenu?.items ?? []
        let had = w.workspaceNames[otherIndex].1
        check("공간 메뉴: 색 여섯과 강조 색 따르기, 지금 색에 체크", colors.count == WorkspaceStore.colorChoices.count + 2 && colors.last?.title == "설정의 강조 색 따르기"
              && colors.filter { $0.state == .on }.count == 1 && (had.isEmpty ? colors.last?.state == .on : colors[WorkspaceStore.colorChoices.firstIndex(of: had) ?? 0].state == .on))
        let pick = WorkspaceStore.colorChoices.first { $0 != had } ?? ""
        colors[WorkspaceStore.colorChoices.firstIndex(of: pick) ?? 0].debugFire()
        check("공간 메뉴: 색을 고르면 그 공간의 색", w.workspaceNames[otherIndex].1 == pick && w.currentWorkspaceIndex == base)
        let icons = w.spaceMenu(otherIndex)?.item(withTitle: "아이콘")?.submenu?.items ?? []
        check("공간 메뉴: 아이콘은 가방(기본)·기본 아이콘·내 그림",
              icons.first?.title == "가방 (기본)" && icons.last?.title == "내 그림 고르기…" && icons.filter { !$0.isSeparatorItem }.count == WorkspaceStore.builtinIcons.count + 2)
        icons.first { $0.title == WorkspaceStore.builtinIcons.first?.name }?.debugFire()
        check("공간 메뉴: 기본 아이콘을 고르면 그 공간에", rail.spaces[otherIndex].builtin == WorkspaceStore.builtinIcons.first?.id)
        w.spaceMenu(otherIndex)?.item(withTitle: "아이콘")?.submenu?.items.first?.debugFire()
        w.spaceMenu(otherIndex)?.item(withTitle: "색")?.submenu?.items.last?.debugFire()
        check("공간 메뉴: 가방(기본)·강조 색 따르기로 되돌림", rail.spaces[otherIndex].builtin == nil && w.workspaceNames[otherIndex].1.isEmpty)

        // +를 우클릭한 목록 메뉴
        let list = w.listMenu().items
        check("목록 메뉴: 공간들(지금 것에 체크) 다음에 만들기·이름 바꾸기·지우기",
              list.prefix(n).map { $0.title.components(separatedBy: "\t")[0] } == names() && list[base].state == .on
              && list.dropFirst(n).map(\.title) == ["", "새 작업 공간 만들기 (지금 화면으로)", "이름 바꾸기", "이 작업 공간 지우기…"])
        check("목록 메뉴: 이름 뒤에 한 줄 요약", list[0].attributedTitle?.string.contains("\t") == true && list[0].attributedTitle?.string.contains("칸") == true)

        // 지우기: 지금 공간이 아닌 것도 지운다. 묻는 말에 바뀔 공간
        let ask = w.confirmDelete
        var asked: [(String, String?)] = []
        w.confirmDelete = { name, next in asked.append((name, next)); return true }
        let gone = names()[n - 1]
        w.spaceMenu(n - 1)?.items.last?.debugFire()
        await wait(0.2)
        check("지우기: 다른 공간을 지우면 지금 공간은 그대로", asked.count == 1 && asked[0].0 == gone && asked[0].1 == nil && w.store.count == n - 1 && names()[w.currentWorkspaceIndex] == before[base])
        rail.debugPress(.space(n - 2))
        await wait(0.2)
        let last = names()[n - 2], prev = names()[n - 3]
        w.spaceMenu(n - 2)?.items.last?.debugFire()
        await wait(0.2)
        check("지우기: 지금 공간을 지우면 바뀔 공간을 알리고 그리로", asked.count == 2 && asked[1].0 == last && asked[1].1 == prev && names()[w.currentWorkspaceIndex] == prev)
        w.confirmDelete = ask
        rail.debugPress(.space(base))
        await wait(0.2)

        // + 누르기: 새 공간을 만들고 이름 고치기
        let count = w.store.count
        rail.debugPress(.add)
        await wait(0.2)
        check("레일 +: 지금 화면으로 새 공간을 만들고 이름 고치기", w.store.count == count + 1 && w.currentWorkspaceIndex == count && w.sidebar.isRenamingWorkspace)
        w.sidebar.debugCommitRename("레일")
        check("레일 +: 고친 이름", names().last == "레일")

        // 목록 보기
        w.setLook(.spaces, SpaceView.list.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        check("목록 보기: 레일이 없고 머리는 단추", rail.superview == nil && !w.sidebar.debugHeader.plain && abs(w.sidebar.debugHeader.left - Tok.spS) < 0.5)
        check("목록 보기: 세션에 Windows와 같은 말로", sessionText().contains("\nspaces=dropdown\n"))
        let sw = w.switchMenu().items
        check("목록 보기: 바꾸기 판은 공간들(1~9, 지금 것에 체크)과 만들기",
              sw.prefix(w.store.count).map(\.keyEquivalent) == (1...w.store.count).map(String.init) && sw[0].keyEquivalentModifierMask.isEmpty
              && sw[w.currentWorkspaceIndex].state == .on && sw.last?.title == "새 작업 공간 만들기 (지금 화면으로)")
        let ordered = w.spaceMenu(0)?.items.map(\.title) ?? []
        check("목록 보기: 공간 메뉴에 위로·아래로 옮기기", ordered.contains("위로 옮기기") && ordered.contains("아래로 옮기기"))
        check("목록 보기: 사이드바 너비에 레일이 없음", abs(w.split.splitViewItems[0].viewController.view.frame.width - w.debugSidebarWidth) < 1)

        // 회전판
        w.setLook(.spaces, SpaceView.carousel.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        let wheel = w.sidebar.carousel
        check("회전판: 머리 자리가 CAROUSEL_H", w.sidebar.debugHeader.wheel && abs(wheel.frame.height - Tok.carouselH) < 0.5 && sessionText().contains("\nspaces=carousel\n"))
        check("회전판: 지금 공간이 가운데 (맨 위에 그린다)", wheel.debugTiles.last == w.currentWorkspaceIndex && Set(wheel.debugTiles).count == w.store.count)
        wheel.debugNoMotion = true
        let start = w.currentWorkspaceIndex
        wheel.debugPress(.next)
        check("회전판: › 다음 공간", w.currentWorkspaceIndex == (start + 1) % w.store.count && wheel.current == w.currentWorkspaceIndex)
        wheel.debugPress(.prev)
        wheel.debugPress(.prev)
        check("회전판: ‹ 두 번이면 이전 공간 (처음에서 끝으로 돈다)", w.currentWorkspaceIndex == (start - 1 + w.store.count) % w.store.count)
        wheel.debugNoMotion = false
        wheel.debugPress(.next)
        if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            check("회전판: 동작 줄이기에서는 바로 멈춤", !wheel.debugSliding && wheel.shift == 0)
        } else {
            check("회전판: 미끄러지는 중", wheel.debugSliding && wheel.shift != 0)
        }
        await wait(0.4)
        check("회전판: 220ms 뒤에 멈춤", !wheel.debugSliding && wheel.shift == 0 && w.currentWorkspaceIndex == start)
        carouselScrollChecks(w, check: check)

        // 레일을 칸 쪽 변에
        w.setLook(.spaces, SpaceView.rail.rawValue)
        w.setLook(.rail, RailEdge.right.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        let host = w.panes.view
        check("오른쪽 레일: 칸 쪽 오른쪽 끝 (작업 막대 아래)", rail.superview === host && abs(rail.frame.maxX - host.bounds.maxX) < 0.5 && abs(rail.frame.minY - Tok.bar) < 0.5 && abs(rail.frame.width - Tok.barW) < 0.5)
        check("오른쪽 레일: 칸들은 띠 앞에서 끝남", abs(w.panes.area.maxX - (rail.frame.minX - Tok.margin)) < 0.5 && sessionText().contains("\nrail=right\n"))
        check("오른쪽 레일: 사이드바 머리는 이름만, 왼쪽 줄 없음", w.sidebar.debugHeader.plain && abs(w.sidebar.debugHeader.left - Tok.spS) < 0.5)
        // 맥은 왼쪽·오른쪽만: Windows가 적은 위·아래는 왼쪽(사이드바 안)으로 보이고, 파일은 그대로 둔다
        w.setLook(.rail, RailEdge.top.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        check("위 레일(Windows 값): 맥에서는 사이드바 안 왼쪽 줄, 파일은 그대로", w.railEdge == .left && rail.superview === w.sidebar.view && abs(w.panes.area.minY - Tok.bar) < 0.5 && sessionText().contains("\nrail=top\n"))
        w.setLook(.rail, RailEdge.bottom.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        check("아래 레일(Windows 값): 맥에서는 사이드바 안 왼쪽 줄", w.railEdge == .left && rail.superview === w.sidebar.view)
        w.setLook(.rail, RailEdge.left.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        check("왼쪽으로 돌리면 사이드바 안으로", rail.superview === w.sidebar.view && abs(w.panes.area.minY - Tok.bar) < 0.5)

        while w.store.count > 1 && w.currentWorkspaceIndex < w.store.count - 1 { w.debugRemoveLastWorkspace() }
        w.saveNow()
    }

    /// 사이드바 접기와 잠시 띄우기 (Windows sidebar.rs의 bar_click·side_collapse·side_track과 같은 규칙)
    static func panelChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let config = SelfTest.configFolder
        func sessionText() -> String { (try? String(contentsOfFile: config + "/session.txt", encoding: .utf8)) ?? "" }
        let rail = w.rail
        let side = w.split.splitViewItems[0]
        func thickness() -> CGFloat { w.window?.contentView?.layoutSubtreeIfNeeded(); return side.viewController.view.frame.width }
        // 마우스 자리는 시험이 정한다 (실제 마우스를 쓰지 않는다)
        var mouse: NSPoint? = .zero
        w.mouseInWindow = { mouse }
        func inWindow(_ v: NSView) -> NSPoint { let r = v.convert(v.bounds, to: nil); return NSPoint(x: r.midX, y: r.midY) }
        w.debugAddWorkspace()
        let current = w.currentWorkspaceIndex

        check("접기: 처음은 열려 있음 (세션 파일이 없을 때)", w.panelShown && !side.isCollapsed && abs(thickness() - w.sideWidth - Tok.barW) < 1)
        // 지금 공간 아이콘을 누르면 접는다: 레일만 남는다
        rail.debugPress(.space(current))
        await wait(0.2)
        check("접기: 지금 공간 아이콘을 누르면 레일만 남음", !w.panelShown && !side.isCollapsed && abs(thickness() - Tok.barW) < 1 && !w.sidebar.panelInWindow && rail.superview === w.sidebar.view)
        check("접기: 공간은 그대로", w.currentWorkspaceIndex == current)
        check("접기: 세션에 Windows와 같은 말로 바로 저장", sessionText().contains("\nside=none\n") && !w.debugSavePending)
        let railEnd = rail.convert(rail.bounds, to: nil).maxX
        let paneStart = w.panes.view.convert(w.panes.view.bounds, to: nil).minX
        // macOS 15까지는 사이드바와 칸 사이에 맥의 나눔 줄 1pt가 있다
        check("접기: 칸이 레일 바로 옆까지 넓어짐 (\(railEnd), \(paneStart))", abs(paneStart - railEnd) <= 1)
        check("접기: 레일 보기에서는 지금 공간 단추가 없음", w.panes.workbar.compact.isHidden)
        let menu = NSMenuItem(title: "", action: #selector(MainWindowController.togglePanel(_:)), keyEquivalent: "")
        _ = w.validateMenuItem(menu)
        check("접기: 메뉴의 사이드바 보기는 체크 없음", menu.state == .off)

        // 머무르면 잠시 띄운다 (0.3초)
        rail.debugSetHover(NSPoint(x: rail.geom.spaces[current].1.midX, y: rail.geom.spaces[current].1.midY))
        check("띄우기: 아이콘에 올리자마자는 아직", !w.floating)
        await wait(0.5)
        let card = w.panelCard
        check("띄우기: 0.3초 머무르면 칸 위에 뜸", w.floating && card.superview === w.panes.view && w.sidebar.panelBox.superview === card.content)
        check("띄우기: 레일 바로 옆, 작업 막대 아래, 기억한 너비", abs(card.contentFrame.minX) < 0.5 && abs(card.contentFrame.minY - Tok.bar) < 0.5 && abs(card.contentFrame.width - w.sideWidth) < 0.5)
        check("띄우기: 칸은 밀리지 않음 (사이드바는 레일 폭 그대로)", abs(thickness() - Tok.barW) < 1)
        check("띄우기: 세션은 그대로 접은 것", sessionText().contains("\nside=none\n"))
        w.window?.contentView?.layoutSubtreeIfNeeded()
        check("띄우기: 패널 머리에 접기 단추", !w.sidebar.collapseButton.isHidden && w.sidebar.collapseButton.window != nil && w.sidebar.collapseButton.tipName == "접기")
        // 레일이나 카드 위에 있으면 닫히지 않고, 나가면 0.4초 뒤에 닫힌다
        mouse = inWindow(card.content)
        await wait(0.7)
        check("띄우기: 패널 위에 있으면 그대로", w.floating)
        mouse = inWindow(rail)
        await wait(0.7)
        check("띄우기: 레일 위에 있어도 그대로", w.floating)
        mouse = NSPoint(x: (w.window?.frame.width ?? 900) - 40, y: 60)
        // 아직 닫히지 않았는지 보는 것이라 wait처럼 늘리지 않는다
        try? await Task.sleep(for: .seconds(0.2))
        check("띄우기: 나간 직후에는 아직", w.floating)
        await wait(0.6)
        check("띄우기: 나가고 0.4초 뒤에 닫힘", !w.floating && card.superview == nil && !w.sidebar.panelInWindow)

        // 떠 있는 동안 지금 공간을 누르면 열어 둔다
        w.floatPanel()
        mouse = inWindow(rail)
        rail.debugPress(.space(current))
        await wait(0.2)
        check("띄운 패널에서 지금 공간을 누르면 열어 둠", w.panelShown && !w.floating && card.superview == nil
              && w.sidebar.panelBox.superview === w.sidebar.view && abs(thickness() - w.sideWidth - Tok.barW) < 1 && sessionText().contains("\nside=main\n"))
        _ = w.validateMenuItem(menu)
        check("열기: 메뉴의 사이드바 보기에 체크", menu.state == .on)
        // 머리의 접기 단추
        w.sidebar.collapseButton.performClick(nil)
        await wait(0.2)
        check("접기 단추: 열어 둔 패널을 접음", !w.panelShown && abs(thickness() - Tok.barW) < 1)
        // 띄운 패널의 접기 단추는 띄운 것만 닫는다
        w.floatPanel()
        w.sidebar.collapseButton.performClick(nil)
        check("접기 단추: 떠 있는 패널은 닫기만", !w.floating && !w.panelShown)
        // 떠 있는 패널에서 위치를 고르면 닫힌다
        w.floatPanel()
        w.sidebar.onPick?(NSHomeDirectory(), false)
        check("띄우기: 위치를 고르면 닫힘", !w.floating && w.panes.active.tab.path == NSHomeDirectory())
        // 패널 밖을 누르면 바로 닫힌다
        w.floatPanel()
        w.debugClickForFloat(at: inWindow(w.panes.active.view))
        check("띄우기: 칸을 누르면 바로 닫힘", !w.floating)
        w.floatPanel()
        w.debugClickForFloat(at: inWindow(card.content))
        check("띄우기: 패널을 누르면 그대로", w.floating)
        w.closeFloat()
        // 메뉴 막대의 사이드바 보기 (⌃⌘S)
        w.togglePanel(nil)
        check("⌃⌘S: 펴기", w.panelShown && abs(thickness() - w.sideWidth - Tok.barW) < 1)
        w.togglePanel(nil)
        check("⌃⌘S: 접기", !w.panelShown)

        // 찾기를 여는 동안만 편다
        w.find(nil)
        await wait(0.2)
        check("찾기: 접어 두었으면 결과를 보이려고 폄 (세션은 그대로)", w.panelShown && abs(thickness() - w.sideWidth - Tok.barW) < 1 && sessionText().contains("\nside=none\n"))
        w.search.close()
        await wait(0.2)
        check("찾기: 닫으면 다시 접음", !w.panelShown && abs(thickness() - Tok.barW) < 1)

        // 다시 켜도 접힌 채
        let again = MainWindowController(persists: false)
        again.window?.contentView?.layoutSubtreeIfNeeded()
        again.placeSidebar()
        again.window?.contentView?.layoutSubtreeIfNeeded()
        check("접기: 다시 켜도 접힌 채", !again.panelShown && abs(again.split.splitViewItems[0].viewController.view.frame.width - Tok.barW) < 1)
        again.window?.close()

        // 목록 보기: 모두 접고 신호등 오른쪽에 지금 공간 단추
        w.setLook(.spaces, SpaceView.list.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        let compact = w.panes.workbar.compact
        let lights = w.window?.standardWindowButton(.zoomButton).map { $0.convert($0.bounds, to: nil).maxX } ?? 0
        check("목록 보기에서 접기: 사이드바를 모두 접음", side.isCollapsed && !w.panelShown)
        check("목록 보기에서 접기: 신호등 오른쪽에 지금 공간 단추 (COMPACT)", !compact.isHidden && abs(compact.frame.width - Tok.wsCompact) < 0.5
              && compact.convert(compact.bounds, to: nil).minX > lights && abs(compact.frame.midY - Tok.bar / 2) < 1 && compact.space.name == w.workspaceNames[w.currentWorkspaceIndex].0)
        check("목록 보기에서 접기: 작업 막대 단추는 지금 공간 단추를 넘지 않음", w.panes.workbar.debugGeom.layout.minX > compact.frame.maxX)
        compact.debugHover(true)
        await wait(0.5)
        check("목록 보기: 단추에 머무르면 칸 왼쪽 여백에서 뜸", w.floating && abs(card.contentFrame.minX - Tok.margin) < 0.5 && abs(card.contentFrame.minY - Tok.bar) < 0.5)
        compact.debugHover(false)
        mouse = inWindow(compact)
        await wait(0.6)
        check("목록 보기: 단추 위에 있으면 그대로", w.floating)
        _ = compact.accessibilityPerformPress()
        await wait(0.2)
        check("목록 보기: 단추를 누르면 열어 둠, 단추는 숨음", w.panelShown && !w.floating && !side.isCollapsed && compact.isHidden)
        check("목록 보기: 머리의 접기 단추는 머리 단추 오른쪽", w.sidebar.collapseButton.convert(w.sidebar.collapseButton.bounds, to: nil).minX > w.sidebar.debugHeaderFrame.maxX)

        // 회전판: 접기 단추는 이름 줄 오른쪽 끝
        w.setLook(.spaces, SpaceView.carousel.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        let wheel = w.sidebar.carousel
        let pin = w.sidebar.collapseButton.convert(w.sidebar.collapseButton.bounds, to: wheel)
        check("회전판: 접기 단추는 이름 줄 오른쪽 끝 (비워 둔 자리)", abs(pin.midY - wheel.geom.nameButton.midY) < 1 && abs(pin.maxX - (wheel.bounds.maxX - Tok.spS)) < 1
              && pin.minX >= wheel.geom.nameButton.maxX)
        w.sidebar.collapseButton.performClick(nil)
        check("회전판: 접으면 지금 공간 단추", side.isCollapsed && !compact.isHidden)

        // 오른쪽 레일: 사이드바는 모두 접고, 띄우면 레일 왼쪽에
        w.setLook(.spaces, SpaceView.rail.rawValue)
        w.setLook(.rail, RailEdge.right.rawValue)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        check("오른쪽 레일에서 접기: 사이드바를 모두 접고 단추 없음", side.isCollapsed && compact.isHidden && rail.superview === w.panes.view)
        w.floatPanel()
        check("오른쪽 레일: 띄우면 레일 바로 왼쪽", w.floating && abs(card.contentFrame.maxX - rail.frame.minX) < 0.5)
        w.closeFloat()
        w.setLook(.rail, RailEdge.left.rawValue)
        w.setPanel(open: true)
        w.window?.contentView?.layoutSubtreeIfNeeded()
        check("되돌림: 레일 왼쪽, 열림", w.panelShown && !side.isCollapsed && abs(thickness() - w.sideWidth - Tok.barW) < 1 && sessionText().contains("\nside=main\n"))
        w.mouseInWindow = { nil }
        while w.store.count > 1 && w.currentWorkspaceIndex < w.store.count - 1 { w.debugRemoveLastWorkspace() }
        w.saveNow()
    }

    static func sidebarWidthChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let config = SelfTest.configFolder
        func sessionText() -> String { (try? String(contentsOfFile: config + "/session.txt", encoding: .utf8)) ?? "" }
        w.window?.contentView?.layoutSubtreeIfNeeded()
        check("사이드바 너비: 고친 적이 없으면 기본 너비이고 적지 않음 (\(w.debugSidebarWidth)pt)", w.store.sideWidth == nil && abs(w.debugSidebarWidth - Tok.sidebarWidth) < 1)
        // 끈 것처럼: 나눔 줄을 옮긴다
        w.debugDragSidebar(to: 300)
        await wait(0.1)
        check("사이드바 너비: 끌어 바꾸면 기억하고 저장을 기다림 (\(w.debugSidebarWidth)pt, 저장 값 \(w.sideWidth))", w.sideWidth == 300 && w.store.sideWidth == 300 && w.debugSavePending)
        w.saveNow()
        check("사이드바 너비: 세션 파일에 Windows와 같은 자리로 적힘", sessionText().contains("\nsidew=300\n"))
        let again = MainWindowController(persists: false)
        again.window?.contentView?.layoutSubtreeIfNeeded()
        again.placeSidebar()
        check("사이드바 너비: 다시 켜도 그대로", again.sideWidth == 300 && abs(again.debugSidebarWidth - 300) < 1)
        again.window?.close()

        // 접고 펴기는 사이드바 보기(⌃⌘S)로 한다: 레일이 안에 있으면 맥의 분할 창 접기로는 끝까지 접히지 않는다
        w.setPanel(open: false)
        await wait(0.1)
        w.setPanel(open: true)
        await wait(0.3)
        check("사이드바 너비: 접었다 펴도 그대로", w.sideWidth == 300 && w.store.sideWidth == 300 && abs(w.debugSidebarWidth - 300) < 1)
        let space = w.store.current
        w.debugAddWorkspace()
        w.switchWorkspace(w.store.count - 1)
        await wait(0.3)
        check("사이드바 너비: 작업 공간을 바꿔도 그대로 (세션에 하나)", w.store.current != space && w.sideWidth == 300 && abs(w.debugSidebarWidth - 300) < 1)
        w.switchWorkspace(space)
        w.debugRemoveLastWorkspace()
        await wait(0.3)
        // 형식에서 220은 Windows의 기본 너비('고친 적 없음'): 꼭 그 값으로 끌어도 기본으로 돌아가지 않는다
        w.debugDragSidebar(to: 220)
        await wait(0.1)
        w.saveNow()
        check("사이드바 너비: 꼭 220으로 두어도 기본으로 돌아가지 않음", w.store.sideWidth == 221 && sessionText().contains("\nsidew=221\n"))
        w.debugDragSidebar(to: Tok.sidebarWidth)
        await wait(0.1)
        w.saveNow()
    }

    /// 묻고 하는 것: 확장자를 바꾸는 이름 바꾸기, 파일을 많이 열기 (임시 폴더에서만. 확인 창은 가짜 답으로)
    static func confirmChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("confirm")
        let many = demo + "/many"
        defer {
            try? FileManager.default.removeItem(atPath: demo)
            try? FileManager.default.removeItem(atPath: (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-fake-trash-\(getpid())"))
        }
        let fm = FileManager.default
        fm.createFile(atPath: demo + "/note.txt", contents: Data("x".utf8))
        try? fm.createDirectory(atPath: many, withIntermediateDirectories: true)
        for i in 1...16 { fm.createFile(atPath: many + "/f\(i).txt", contents: Data("x".utf8)) }
        let p = w.panes.active
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        func arrive(_ path: String, _ ok: () -> Bool = { true }) async -> Bool {
            for _ in 0..<30 {
                if p.tab.path == path && p.tab.listing != nil && !p.tab.loading && FileDesk.shared.busy == 0 && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        let keepExt = PaneViewController.confirmExtension, keepMany = PaneViewController.confirmOpenMany, keepOpen = PaneViewController.openFiles
        defer {
            PaneViewController.confirmExtension = keepExt
            PaneViewController.confirmOpenMany = keepMany
            PaneViewController.openFiles = keepOpen
        }
        p.go(demo)
        _ = await arrive(demo)

        // 확장자를 바꾸면 묻는다
        var asked: [[String]] = []
        var answer = false
        PaneViewController.confirmExtension = { asked.append([$0, $1]); return answer }
        _ = pick("note.txt", in: p)
        p.renameSelection()
        p.renaming?.end("note.md")
        await wait(0.3)
        check("확장자 경고: 확장자를 바꾸면 묻는다 (바꾸기 전 이름, 친 이름)", asked == [["note.txt", "note.md"]])
        check("확장자 경고: 아니요면 바꾸지 않고 친 이름 그대로 이름 칸을 다시 엶", names().contains("note.txt") && !names().contains("note.md") && p.renaming?.field.stringValue == "note.md")
        answer = true
        p.renaming?.end("note.md")
        let renamed = await arrive(demo) { names().contains("note.md") }
        check("확장자 경고: 예면 바꿈", renamed && asked.count == 2 && !names().contains("note.txt"))
        _ = pick("note.md", in: p)
        p.renameSelection()
        p.renaming?.end("memo.md")
        let same = await arrive(demo) { names().contains("memo.md") }
        check("확장자 경고: 확장자가 그대로면 묻지 않음", same && asked.count == 2)
        _ = pick("memo.md", in: p)
        p.renameSelection()
        p.renaming?.end("memo.MD")
        _ = await arrive(demo) { names().contains("memo.MD") }
        check("확장자 경고: 대소문자만 바꾸면 묻지 않음", asked.count == 2)
        _ = pick("문서", in: p)
        p.renameSelection()
        p.renaming?.end("문서.v2")
        let folder = await arrive(demo) { names().contains("문서.v2") }
        check("확장자 경고: 폴더 이름은 묻지 않음", folder && asked.count == 2)

        // 파일을 15개 넘게 열면 묻는다
        var opened: [URL] = []
        var counts: [Int] = []
        var open = false
        PaneViewController.openFiles = { opened += $0 }
        PaneViewController.confirmOpenMany = { counts.append($0); return open }
        p.go(many)
        _ = await arrive(many) { names().count == 16 }
        p.selectFirstRows(16)
        p.openSelection()
        await wait(0.4)
        check("많이 열기: 16개를 열면 묻고, 아니요면 열지 않음", counts == [16] && opened.isEmpty)
        open = true
        p.openSelection()
        for _ in 0..<20 where opened.count < 16 { await wait(0.1) }
        check("많이 열기: 예면 모두 엶", counts == [16, 16] && opened.count == 16)
        opened = []
        p.selectFirstRows(15)
        p.openSelection()
        for _ in 0..<20 where opened.count < 15 { await wait(0.1) }
        check("많이 열기: 15개까지는 묻지 않음", counts.count == 2 && opened.count == 15)
        p.go(NSHomeDirectory())
        await wait(0.3)
    }

    /// 아이콘 보기의 썸네일: 그림은 맥의 미리 보기 그림으로, 나머지는 종류 아이콘 (임시 폴더에서만)
    static func thumbChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("thumb")
        defer { try? FileManager.default.removeItem(atPath: demo) }
        try? demoPNG().write(to: URL(fileURLWithPath: demo + "/pic.png"))
        FileManager.default.createFile(atPath: demo + "/memo.txt", contents: Data("x".utf8))
        let p = w.panes.active
        p.go(demo)
        for _ in 0..<30 where !(p.tab.path == demo && (p.tab.listing?.count ?? 0) == 5 && !p.tab.loading) { await wait(0.1) }
        func row(_ name: String) -> Int { p.tab.listing.flatMap { l in (0..<l.count).first { l.name(at: $0).precomposedStringWithCanonicalMapping == name } } ?? -1 }
        let item = p.tab.listing.map { $0[row("pic.png")] }
        check("썸네일: 그림과 PDF만 (글·폴더는 종류 아이콘)", item.map(Thumbs.wants) == true
              && p.tab.listing.map { !Thumbs.wants($0[row("memo.txt")]) && !Thumbs.wants($0[row("문서")]) } == true)
        let before = p.tab.stop
        p.setStop(.iconM)
        await wait(0.3)
        check("썸네일: 받기 전에도 항목은 보임 (종류 아이콘으로)", p.debugIconName(row: row("pic.png")) == "pic.png")
        for _ in 0..<40 where !p.debugIconThumb(row: row("pic.png")) { await wait(0.1) }
        check("썸네일: 아이콘 보기에서 그림 파일은 그 그림으로", p.debugIconThumb(row: row("pic.png")))
        check("썸네일: 글 파일과 폴더는 종류 아이콘 그대로", !p.debugIconThumb(row: row("memo.txt")) && !p.debugIconThumb(row: row("문서")))
        check("썸네일: 받은 그림을 기억함", item.map { Thumbs.cached(Thumbs.key($0, side: ViewStop.iconM.iconSize ?? 80)) != nil } == true)
        p.setStop(before)
        p.go(NSHomeDirectory())
        await wait(0.3)
    }

    /// 작은 마우스 조작: 탭 줄의 휠, 사이드바의 가운데 단추, 마우스 옆 단추 (실제 마우스 대신 그 동작을 부른다)
    static func mouseChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        w.panes.setLayout(.one)
        await wait(0.3)
        let p = w.panes.active
        while p.tabs.count > 1 { p.closeTab(p.tabs.count - 1) }
        let home = NSHomeDirectory()
        p.go(home)
        p.newTab(path: "/Library")
        p.newTab(path: "/System")
        await wait(0.3)
        let strip = p.debugTabStrip
        check("탭 줄 휠: 준비 (탭 셋, 셋째가 지금 탭)", p.tabs.count == 3 && p.current == 2 && strip.onWheel != nil)
        strip.onWheel?(1)
        check("탭 줄 휠: 아래로 굴리면 다음 탭 (끝에서 처음으로)", p.current == 0)
        strip.onWheel?(-1)
        check("탭 줄 휠: 위로 굴리면 이전 탭", p.current == 2)
        while p.tabs.count > 1 { p.closeTab(p.tabs.count - 1) }
        await wait(0.2)

        // 마우스 옆 단추: 3 뒤로, 4 앞으로
        p.go("/Library")
        await wait(0.3)
        check("옆 단추: 뒤로", w.sideButton(3, at: nil) && p.tab.path == home)
        await wait(0.2)
        check("옆 단추: 앞으로", w.sideButton(4, at: nil) && p.tab.path == "/Library")
        check("옆 단추: 다른 단추는 받지 않음", !w.sideButton(2, at: nil) && !w.sideButton(5, at: nil) && p.tab.path == "/Library")
        w.panes.setLayout(.twoH)
        await wait(0.4)
        let left = w.panes.panes[0], right = w.panes.panes[1]
        let rightPath = right.tab.path
        right.go("/usr")
        await wait(0.3)
        w.panes.paneDidActivate(left)
        let overRight = right.view.convert(NSPoint(x: right.view.bounds.midX, y: right.view.bounds.midY), to: nil)
        check("옆 단추: 마우스 아래의 칸이 움직임 (지금 칸이 아니어도)", w.sideButton(3, at: overRight) && right.tab.path == rightPath && left.tab.path == "/Library")
        w.panes.setLayout(.one)
        await wait(0.3)

        // 사이드바의 가운데 단추: 폴더 줄을 새 탭에서 (설정과 상관없이)
        let q = w.panes.active
        while q.tabs.count > 1 { q.closeTab(q.tabs.count - 1) }
        q.go("/usr")
        await wait(0.3)
        w.sidebar.debugMiddleClick(path: home)
        await wait(0.3)
        check("사이드바 가운데 단추: 그 폴더가 새 탭으로", q.tabs.map(\.path) == ["/usr", home] && q.current == 1)
        while q.tabs.count > 1 { q.closeTab(q.tabs.count - 1) }
        q.go(home)
        await wait(0.3)
    }

    /// 목록의 폴더를 새 탭에서 열기: 우클릭 메뉴, ⌘Return, 가운데 단추 (임시 폴더에서만)
    static func openTabChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("opentab")
        defer { try? FileManager.default.removeItem(atPath: demo) }
        FileManager.default.createFile(atPath: demo + "/memo.txt", contents: Data("x".utf8))
        let p = w.panes.active
        while p.tabs.count > 1 { p.closeTab(p.tabs.count - 1) }
        p.go(demo)
        for _ in 0..<30 where !(p.tab.path == demo && (p.tab.listing?.count ?? 0) == 4 && !p.tab.loading) { await wait(0.1) }
        func sub(_ name: String) -> String { demo + "/" + name.decomposedStringWithCanonicalMapping }
        func row(_ name: String) -> Int { p.tab.listing.flatMap { l in (0..<l.count).first { l.name(at: $0).precomposedStringWithCanonicalMapping == name } } ?? -1 }
        func paths() -> [String] { p.tabs.map(\.path) }
        func closeExtra() { while p.tabs.count > 1 { p.closeTab(p.tabs.count - 1) } }

        let folderMenu = p.contextMenu(row: row("문서"))
        check("새 탭에서 열기: 폴더의 우클릭 메뉴에 (열기 바로 아래)", folderMenu?.items.prefix(2).map(\.title) == ["열기", "새 탭에서 열기"])
        check("새 탭에서 열기: 파일의 우클릭 메뉴에는 없음", p.contextMenu(row: row("memo.txt"))?.items.contains { $0.title == "새 탭에서 열기" } == false)
        // 다른 앱으로 열기: 파일의 우클릭 메뉴에 하위 메뉴로 (앱 목록과 여는 길은 가짜로 끼운다: 실제 앱을 띄우지 않는다)
        let (oldApps, oldOpen, oldChoose) = (OpenWith.apps, OpenWith.open, OpenWith.choose)
        let appA = URL(fileURLWithPath: "/Applications/가짜 A.app"), appB = URL(fileURLWithPath: "/Applications/가짜 B.app"), appC = URL(fileURLWithPath: "/Applications/가짜 C.app")
        var openedWith: [(files: [String], app: String)] = []
        OpenWith.apps = { _ in (appA, [appB]) }
        OpenWith.open = { files, app in openedWith.append((files.map(\.lastPathComponent), app.lastPathComponent)) }
        OpenWith.choose = { appC }
        let fileMenu = p.contextMenu(row: row("memo.txt"))
        let withMenu = fileMenu?.items.first { $0.title == "다른 앱으로 열기" }?.submenu
        check("다른 앱으로 열기: 파일의 우클릭 메뉴에 (열기 바로 아래), 기본 앱이 맨 위",
              fileMenu?.items.prefix(2).map(\.title) == ["열기", "다른 앱으로 열기"]
                  && withMenu?.items.map(\.title) == ["가짜 A", "", "가짜 B", "", "기타…", "", "‘.txt’ 첫 메뉴에 두기"])
        check("다른 앱으로 열기: 폴더의 우클릭 메뉴에는 없음", folderMenu?.items.contains { $0.title == "다른 앱으로 열기" } == false)
        for title in ["가짜 B", "기타…"] {
            if let item = withMenu?.items.first(where: { $0.title == title }), let action = item.action { NSApp.sendAction(action, to: item.target, from: item) }
        }
        check("다른 앱으로 열기: 고른 앱으로 그 파일을 열고, 기타…는 직접 고른 앱으로",
              openedWith.map(\.app) == ["가짜 B.app", "가짜 C.app"] && openedWith.allSatisfy { $0.files == ["memo.txt"] })

        // 확장자별 줄 (#179, Windows와 같은 menus.txt): 첫 메뉴에 두기 → 열기 바로 아래에 줄 → 누르면 그 앱으로
        openedWith = []
        func send(_ item: NSMenuItem?) { if let item, let action = item.action { NSApp.sendAction(action, to: item.target, from: item) } }
        func pins() -> NSMenu? {
            p.contextMenu(row: row("memo.txt"))?.items.first { $0.title == "다른 앱으로 열기" }?.submenu?.items.first { $0.title == "‘.txt’ 첫 메뉴에 두기" }?.submenu
        }
        check("확장자별 줄: 첫 메뉴에 두기에 그 파일을 여는 앱들, 처음에는 체크 없음",
              pins()?.items.map(\.title) == ["가짜 A", "가짜 B"] && pins()?.items.allSatisfy { $0.state == .off } == true && MenuApps.all().isEmpty)
        send(pins()?.items.first { $0.title == "가짜 B" })
        check("확장자별 줄: 두면 menus.txt에 적히고 체크", MenuApps.all() == [MenuApps.App(ext: "txt", name: "가짜 B", id: appB.path)]
              && pins()?.items.first { $0.title == "가짜 B" }?.state == .on && p.toast.text == "첫 메뉴에 ‘가짜 B에서 열기’를 두었어요")
        let withLine = p.contextMenu(row: row("memo.txt"))
        check("확장자별 줄: 열기 바로 아래에 ‘앱에서 열기’", withLine?.items.prefix(3).map(\.title) == ["열기", "가짜 B에서 열기", "다른 앱으로 열기"])
        check("확장자별 줄: 폴더에는 없음", p.contextMenu(row: row("문서"))?.items.contains { $0.title == "가짜 B에서 열기" } == false)
        send(withLine?.items.first { $0.title == "가짜 B에서 열기" })
        check("확장자별 줄: 누르면 그 앱으로 연다", openedWith.map(\.app) == ["가짜 B.app"] && openedWith.first?.files == ["memo.txt"])
        OpenWith.apps = { _ in (appA, []) }
        send(p.contextMenu(row: row("memo.txt"))?.items.first { $0.title == "가짜 B에서 열기" })
        check("확장자별 줄: 그 파일을 열 수 있는 앱에 없으면 열지 않고 알림",
              openedWith.count == 1 && p.toast.text == "‘가짜 B’ 앱을 찾지 못했어요 · 설정에서 뺄 수 있어요")
        OpenWith.apps = { _ in (appA, [appB]) }
        send(pins()?.items.first { $0.title == "가짜 B" })
        check("확장자별 줄: 다시 누르면 빼고 줄도 사라짐", MenuApps.all().isEmpty
              && p.contextMenu(row: row("memo.txt"))?.items.contains { $0.title == "가짜 B에서 열기" } == false)
        // 설정 창의 우클릭 메뉴: 옮기기·빼기
        _ = MenuApps.toggle(ext: "txt", name: "가짜 A", id: appA.path)
        _ = MenuApps.toggle(ext: "md", name: "가짜 B", id: appB.path)
        let menuModel = SettingsModel(indexAtStartup: false, save: { _ in true }, onChange: { _ in },
                                      places: SearchPlaces(icloud: { false }, setICloud: { _ in true }, folders: { [] }, add: { _ in true }, remove: { _ in true }), onPlaces: {})
        check("설정 우클릭 메뉴: 둔 줄이 차례대로", menuModel.menuApps.map(\.label) == ["가짜 A에서 열기", "가짜 B에서 열기"])
        menuModel.moveMenuApp(1, up: true)
        check("설정 우클릭 메뉴: 위로 옮기기", menuModel.menuApps.map(\.ext) == ["md", "txt"] && MenuApps.all().map(\.ext) == ["md", "txt"])
        menuModel.removeMenuApp(0)
        check("설정 우클릭 메뉴: 빼면 알리고 파일에서도 빠짐",
              menuModel.menuApps.map(\.ext) == ["txt"] && menuModel.menuNote == "‘.md’ 파일의 첫 메뉴에서 ‘가짜 B에서 열기’를 뺐어요")
        menuModel.removeMenuApp(0)
        (OpenWith.apps, OpenWith.open, OpenWith.choose) = (oldApps, oldOpen, oldChoose)
        if let item = p.contextMenu(row: row("문서"))?.items.first(where: { $0.title == "새 탭에서 열기" }), let action = item.action {
            NSApp.sendAction(action, to: item.target, from: item)
        }
        await wait(0.3)
        check("새 탭에서 열기: 메뉴를 누르면 그 폴더가 새 탭으로 (지금 탭 옆에, 지금 탭이 됨)", paths() == [demo, sub("문서")] && p.current == 1 && (p.tab.listing?.count ?? 0) > 0)
        closeExtra()
        await wait(0.2)

        // ⌘Return: 고른 폴더마다 새 탭
        p.select(rows: IndexSet([row("문서"), row("사진")]))
        let key = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0, windowNumber: w.window?.windowNumber ?? 0, context: nil,
                                   characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 36)!
        p.table.keyDown(with: key)
        await wait(0.3)
        check("새 탭에서 열기: ⌘Return은 고른 폴더마다 새 탭", p.tabs.count == 3 && Set(paths().dropFirst()) == [sub("문서"), sub("사진")] && p.renaming == nil)
        closeExtra()
        await wait(0.2)

        // 가운데 단추: 그 줄의 폴더를 새 탭에서. 고른 것은 건드리지 않는다
        _ = pick("memo.txt", in: p)
        p.openInTab(row: row("업무"))
        await wait(0.3)
        check("새 탭에서 열기: 가운데 단추로 누른 폴더가 새 탭으로", paths() == [demo, sub("업무")] && p.current == 1)
        p.selectTab(0)
        await wait(0.2)
        check("새 탭에서 열기: 원래 탭의 선택은 그대로", p.selectedItems.map(\.name) == ["memo.txt"])
        p.openInTab(row: row("memo.txt"))
        check("새 탭에서 열기: 가운데 단추로 파일을 누르면 아무 일 없음", p.tabs.count == 2)
        closeExtra()
        p.go(NSHomeDirectory())
        await wait(0.3)
    }

    /// 경로 입력: 경로 막대 자리의 입력 칸에 경로를 쳐서 가기 (임시 폴더와 시스템 폴더만 연다)
    static func addressChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("address")
        defer { try? FileManager.default.removeItem(atPath: demo) }
        let p = w.panes.active
        let bar = p.debugPathBar
        let enter = #selector(NSResponder.insertNewline(_:)), esc = #selector(NSResponder.cancelOperation(_:))
        func arrive(_ path: String) async -> Bool {
            for _ in 0..<30 {
                if p.tab.path == path && p.tab.listing != nil && !p.tab.loading { return true }
                await wait(0.1)
            }
            return false
        }
        p.go(demo)
        _ = await arrive(demo)

        let item = NSApp.mainMenu?.items.first { $0.title == "이동" }?.submenu?.items.first { $0.action == #selector(MainWindowController.typePath(_:)) }
        check("메뉴: 경로 입력 ⌘L", item?.keyEquivalent == "l" && item?.keyEquivalentModifierMask == .command)
        check("경로 입력: 평소에는 입력 칸이 없고 경로가 보임", !p.debugAddress.shown && !bar.addressing)
        w.typePath(nil)
        await wait(0.1)
        check("경로 입력: ⌘L로 경로 막대 자리에 입력 칸이 열리고 지금 경로가 든 채 키보드를 받음",
              p.debugAddress.shown && p.debugAddress.typing && p.debugAddress.text == demo && bar.addressField.placeholderString == nil)
        check("경로 입력: 지금 경로가 모두 골라져 있음", bar.addressField.currentEditor()?.selectedRange == NSRange(location: 0, length: (demo as NSString).length))
        check("경로 입력: 손쉬운 사용 이름", bar.addressField.accessibilityLabel() == "경로 입력")

        let went = p.debugAddressKey(enter, typed: "/usr/lib")
        check("경로 입력: Return으로 그 폴더로 가고 칸이 닫힘", await arrive("/usr/lib") && went && !p.debugAddress.shown && p.tab.back.last == demo)
        w.typePath(nil)
        _ = p.debugAddressKey(esc, typed: "/usr/share")
        await wait(0.2)
        check("경로 입력: Esc는 가지 않고 닫음", p.tab.path == "/usr/lib" && !p.debugAddress.shown)

        w.typePath(nil)
        _ = p.debugAddressKey(enter, typed: "~")
        check("경로 입력: ~는 홈", await arrive(NSHomeDirectory()))
        w.typePath(nil)
        _ = p.debugAddressKey(enter, typed: "  \"" + demo + "\"  ")
        check("경로 입력: 앞뒤 빈칸과 따옴표는 뗌", await arrive(demo))
        let work = demo + "/" + "업무".decomposedStringWithCanonicalMapping
        w.typePath(nil)
        _ = p.debugAddressKey(enter, typed: "업무")
        check("경로 입력: /로 시작하지 않으면 지금 폴더에서 셈", await arrive(work))
        w.typePath(nil)
        _ = p.debugAddressKey(enter, typed: "../" + "문서/회의록.md")
        let docs = demo + "/" + "문서".decomposedStringWithCanonicalMapping
        let found = await arrive(docs)
        await wait(0.2)
        check("경로 입력: 파일 경로면 그 폴더에서 그 파일을 고름", found && p.selectedItems.map { $0.name.precomposedStringWithCanonicalMapping } == ["회의록.md"])

        w.typePath(nil)
        _ = p.debugAddressKey(enter, typed: demo + "/nowhere")
        await wait(0.2)
        check("경로 입력: 없는 경로면 가지 않고 알림", p.tab.path == docs && !p.debugAddress.shown && !p.toast.isHidden && p.toast.text.contains("찾을 수 없어요"))
        p.toast.hide()
        w.typePath(nil)
        _ = p.debugAddressKey(enter, typed: "   ")
        check("경로 입력: 비우고 Return이면 그대로", p.tab.path == docs && !p.debugAddress.shown)

        var opened: [URL] = []
        let realOpen = p.openURL
        p.openURL = { opened.append($0) }
        w.typePath(nil)
        _ = p.debugAddressKey(enter, typed: "smb://server/share")
        p.openURL = realOpen
        check("경로 입력: 공유 주소는 맥에 맡김", opened.map(\.absoluteString) == ["smb://server/share"] && p.tab.path == docs)

        // 경로 막대의 빈 곳을 눌러도 열린다. 치는 동안 탭이 바뀌면 닫힌다
        bar.onEmptyClick?()
        await wait(0.1)
        check("경로 입력: 경로 막대의 빈 곳을 눌러도 열림", p.debugAddress.shown && p.debugAddress.text == docs)
        p.newTab()
        await wait(0.3)
        check("경로 입력: 탭이 바뀌면 닫힘", !p.debugAddress.shown)
        p.closeTab()
        await wait(0.2)

        // 걸러 보는 중에 열어도 거르기 칩은 칩 줄에 그대로 (경로 입력 상자는 경로 줄, 거르기 칩은 칩 줄: Windows와 같다)
        w.filterHere(nil)
        p.debugTypeFilter("회의")
        w.typePath(nil)
        await wait(0.1)
        check("경로 입력: 걸러 보는 중에도 거르기 칩은 칩 줄에 그대로", p.debugAddress.shown && p.debugFilter.shown && p.tab.filter == "회의")
        _ = p.debugAddressKey(esc)
        await wait(0.1)
        check("경로 입력: 닫아도 거르기 칩은 그대로", !p.debugAddress.shown && p.debugFilter.shown && p.debugFilter.text == "회의")
        p.clearFilter()
        // Tab 완성: 치던 폴더 이름을 채운다 (폴더만, 대소문자 가리지 않고)
        let comp = demo + "/완성"
        for name in ["alpha-one", "alpha-two", "Beta", "한글 폴더", ".숨김"] { try? FileManager.default.createDirectory(atPath: comp + "/" + name, withIntermediateDirectories: true) }
        FileManager.default.createFile(atPath: comp + "/alpha.txt", contents: Data())
        FileManager.default.createFile(atPath: comp + "/gamma.txt", contents: Data())
        p.go(comp)
        _ = await arrive(comp)
        let tab = #selector(NSResponder.insertTab(_:))
        func completes(_ typed: String) -> String {
            w.typePath(nil)
            let took = p.debugAddressKey(tab, typed: typed)
            let text = p.debugAddress.text
            _ = p.debugAddressKey(esc)
            return took ? text : "(Tab을 받지 않음)"
        }
        check("경로 완성: 하나뿐이면 그 폴더 이름과 /", completes(comp + "/be") == comp + "/Beta/")
        check("경로 완성: 여럿이면 함께 시작하는 데까지", completes(comp + "/al") == comp + "/alpha-")
        check("경로 완성: 더 채울 것이 없으면 그대로", completes(comp + "/alpha-") == comp + "/alpha-" && completes(comp + "/없는") == comp + "/없는")
        check("경로 완성: 파일은 채우지 않음", completes(comp + "/gam") == comp + "/gam")
        check("경로 완성: 지금 폴더에서 세는 경로와 한글", completes("한") == "한글 폴더/" && completes("alpha-o") == "alpha-one/")
        check("경로 완성: 숨긴 폴더는 .으로 시작할 때만", completes(comp + "/.") == comp + "/.숨김/" && completes("~") == "~/")
        check("경로 완성: 채운 뒤에도 입력 칸은 열려 있고 Return으로 감", { w.typePath(nil); _ = p.debugAddressKey(tab, typed: "be"); return p.debugAddress.shown && p.debugAddressKey(enter) }())
        check("경로 완성: 채운 폴더로 이동", await arrive(comp + "/Beta"))
        p.go(NSHomeDirectory())
        _ = await arrive(NSHomeDirectory())
    }

    /// 탭 끌기: 빈자리 계산, 같은 칸에서 순서 바꾸기, 다른 칸으로 옮기기 (실제로 마우스로 끄는 것은 해 보지 못한다)
    static func tabDragChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        // 계산은 공용 코드 (Windows와 같다)
        let three: [CGFloat] = [100, 100, 100]
        check("탭 끌기: 끌지 않으면 제자리", StripPlan.make(sizes: three, origin: 0) == StripPlan(targets: [0, 100, 200], insert: 3, end: 300))
        check("탭 끌기: 첫 탭을 맨 뒤로 끌면 나머지가 당겨지고 맨 뒤가 빔",
              StripPlan.make(sizes: three, origin: 0, skip: 0, drop: (250, 100)) == StripPlan(targets: [nil, 0, 100], insert: 3, end: 300))
        check("탭 끌기: 다른 칸에서 온 탭을 가운데에 놓으려 하면 그 자리가 빔",
              StripPlan.make(sizes: three, origin: 0, drop: (140, 80)) == StripPlan(targets: [0, 180, 280], insert: 1, end: 380))

        // 같은 칸에서 순서 바꾸기: 홈, 라이브러리, 시스템
        w.panes.setLayout(.one)
        await wait(0.3)
        let p = w.panes.active
        while p.tabs.count > 1 { p.closeTab(p.tabs.count - 1) }
        let first = p.tab.path
        p.newTab(path: "/Library")
        p.newTab(path: "/System")
        await wait(0.4)
        let strip = p.debugTabStrip
        strip.debugNoMotion = true
        func order() -> [String] { p.tabs.map(\.path) }
        /// 탭 줄 s에서 skip을 뺀 탭들을 앞에서부터 놓았을 때 k개 뒤(그 다음 칩과의 사이)의 x: 칩은 이름 길이대로라 폭이 저마다 다르다
        func dropX(_ s: FolderTabStrip, skip: Int?, after k: Int) -> CGFloat {
            let widths = s.items.indices.filter { $0 != skip }.map { s.slotRect($0).width }
            return widths.prefix(k).reduce(s.slotRect(0).minX) { $0 + $1 + s.dragGap } - s.dragGap / 2 - 1
        }
        let o = strip.slotRect(0).minX
        check("탭 끌기: 준비 (탭 셋, 칩은 이름 길이대로)", order() == [first, "/Library", "/System"] && strip.slotRect(0).width > 0 && strip.slotRect(1).minX > strip.slotRect(0).maxX)

        w.panes.debugDragTab(pane: 0, tab: 0, to: 0, x: dropX(strip, skip: 0, after: 2) + 40, hold: true)
        check("탭 끌기: 끄는 동안 카드가 뜨고 그 탭은 줄에서 빠짐", !w.panes.tabCard.isHidden && w.panes.tabCard.title == p.tabs[0].title && strip.debugDragSkip == 0)
        check("탭 끌기: 다른 탭이 당겨지고 놓을 자리가 빔", strip.debugDragGoals == [nil, o, o + strip.slotRect(1).width + strip.dragGap])
        w.panes.debugDropTab()
        check("탭 끌기: 맨 뒤에 놓으면 맨 뒤로, 옮긴 탭이 지금 탭", order() == ["/Library", "/System", first] && p.current == 2 && p.tab.path == first)
        check("탭 끌기: 놓으면 카드가 사라지고 줄이 제자리로", w.panes.tabCard.isHidden && strip.debugDragSkip == nil && strip.debugDragGoals == nil)
        check("탭 끌기: 옮긴 탭의 목록이 그대로 보임", (p.tab.listing?.count ?? 0) > 0)
        check("탭 끌기: 다시 읽기 전에도 보이는 줄이 옮긴 탭의 것", p.debugShownRows == (p.tab.listing?.count ?? -1))
        // 가끔 실패한다 (원인을 아직 모른다): 실패한 때의 모습을 적어 둔다
        if (p.tab.listing?.count ?? 0) == 0 {
            print("참고  탭 끌기 실패 때: 경로 \(p.tab.path), 읽는 중 \(p.tab.loading), 목록 \(p.tab.listing.map { "\($0.count)개" } ?? "없음"), 오류 \(p.tab.error ?? "없음"), 거른 글자 [\(p.tab.filter)]")
        }

        w.panes.debugDragTab(pane: 0, tab: 2, to: 0, x: dropX(strip, skip: 2, after: 0))
        check("탭 끌기: 맨 앞에 놓으면 맨 앞으로", order() == [first, "/Library", "/System"] && p.current == 0)
        w.panes.debugDragTab(pane: 0, tab: 0, to: 0, x: dropX(strip, skip: 0, after: 1))
        check("탭 끌기: 가운데에 놓으면 가운데로", order() == ["/Library", first, "/System"] && p.current == 1)
        w.panes.debugDragTab(pane: 0, tab: 1, to: 0, x: dropX(strip, skip: 1, after: 1))
        check("탭 끌기: 제자리에 놓으면 그대로", order() == ["/Library", first, "/System"] && p.current == 1)
        // 끄는 도중 Esc: 그만두고 제자리로. 그 뒤 마우스를 움직이거나 떼어도 옮겨지지 않는다
        let endX = dropX(strip, skip: 0, after: 2) + 40
        w.panes.debugDragTab(pane: 0, tab: 0, to: 0, x: endX, hold: true)
        check("탭 끌기 Esc: 끄는 동안 Esc를 받을 준비가 됨", w.panes.tabDrag != nil && w.panes.tabDragKeys != nil)
        w.panes.cancelTabDrag()
        check("탭 끌기 Esc: 그만두면 카드가 사라지고 순서는 그대로", w.panes.tabDrag == nil && w.panes.tabDragKeys == nil && w.panes.tabCard.isHidden && order() == ["/Library", first, "/System"] && p.current == 1)
        w.panes.dragTab(p, .moved, at: strip.convert(NSPoint(x: endX, y: strip.bounds.midY), to: nil))
        w.panes.dragTab(p, .ended, at: strip.convert(NSPoint(x: endX, y: strip.bounds.midY), to: nil))
        check("탭 끌기 Esc: 그 뒤 마우스를 떼어도 옮겨지지 않음", order() == ["/Library", first, "/System"] && w.panes.tabCard.isHidden)
        w.panes.debugDragTab(pane: 0, tab: 2, to: 0, x: 0, onList: true)
        check("탭 끌기: 제 칸의 목록 위에 놓으면 그대로 (누른 탭이 지금 탭이 될 뿐)", order() == ["/Library", first, "/System"] && w.panes.tabCard.isHidden && strip.debugDragSkip == nil)
        // 사이드바에 놓기 (Windows #181): Pinned 구역에 놓으면 그 폴더를 고정하고 탭은 그대로, 즐겨찾기 구역이면 즐겨찾기
        if let pinAt = w.sidebar.debugTabDropPoint(.pin) {
            w.panes.debugDragTab(pane: 0, tab: 0, toWindow: pinAt, hold: true)
            check("탭을 사이드바에: 고정한 곳 위면 그 구역에 테두리", w.panes.tabDrag?.side == .pin && w.sidebar.debugTabDropShown)
            w.panes.debugDropTab()
            check("탭을 사이드바에: 놓으면 고정, 탭은 그대로", w.store.isPinned("/Library") && order() == ["/Library", first, "/System"]
                  && w.panes.tabCard.isHidden && !w.sidebar.debugTabDropShown && strip.debugDragSkip == nil)
            w.sidebar.onUnpin?("/Library")
        } else { check("탭을 사이드바에: 고정한 곳 구역이 보임", false) }
        if let favAt = w.sidebar.debugTabDropPoint(.favorite) {
            let favsBefore = w.sidebar.favoritePaths
            w.panes.debugDragTab(pane: 0, tab: 2, toWindow: favAt, hold: true)
            check("탭을 사이드바에: 즐겨찾기 위면 즐겨찾기로", w.panes.tabDrag?.side == .favorite)
            w.panes.cancelTabDrag()
            check("탭을 사이드바에: 그만두면(Esc) 아무것도 넣지 않음", w.panes.tabDrag == nil && !w.sidebar.debugTabDropShown && order() == ["/Library", first, "/System"]
                  && w.sidebar.favoritePaths == favsBefore)
        }
        // 레일의 지금 공간 아이콘 (Windows tab_pin_target): 놓으면 고정하고 그 아이콘에 놓을 자리를 보인다. 다른 공간 아이콘은 놓을 곳이 아니다
        if w.spaceView == .rail, let railAt = w.rail.debugCurrentPoint {
            w.panes.debugDragTab(pane: 0, tab: 0, toWindow: railAt, hold: true)
            check("탭을 레일에: 지금 공간 아이콘 위면 고정 자리 (사이드바 테두리는 없음)",
                  w.panes.tabDrag?.side == .pin && w.rail.debugDropLit && !w.sidebar.debugTabDropShown)
            w.panes.debugDropTab()
            check("탭을 레일에: 놓으면 고정, 탭은 그대로", w.store.isPinned("/Library") && order() == ["/Library", first, "/System"]
                  && w.panes.tabCard.isHidden && !w.rail.debugDropLit)
            w.sidebar.onUnpin?("/Library")
            if let otherAt = w.rail.debugOtherPoint {
                w.panes.debugDragTab(pane: 0, tab: 0, toWindow: otherAt, hold: true)
                check("탭을 레일에: 다른 공간 아이콘은 놓을 곳이 아님", w.panes.tabDrag != nil && w.panes.tabDrag?.side == nil && !w.rail.debugDropLit)
                w.panes.cancelTabDrag()
            }
        } else { check("탭을 레일에: 레일이 보임", false) }
        // 새 탭은 지금 탭 바로 뒤에 생긴다: 시작 화면 탭의 자리를 찾아 쓴다
        p.newTab(path: PaneTab.startPath)
        if let start = p.tabs.firstIndex(where: \.isStart), let pinAt = w.sidebar.debugTabDropPoint(.pin) {
            w.panes.debugDragTab(pane: 0, tab: start, toWindow: pinAt, hold: true)
            check("탭을 사이드바에: 시작 화면 탭은 넣을 폴더가 없어 놓을 곳이 아님", w.panes.tabDrag != nil && w.panes.tabDrag?.side == nil)
            w.panes.cancelTabDrag()
        }
        if let start = p.tabs.firstIndex(where: \.isStart) { p.closeTab(start) }
        check("탭을 사이드바에: 시험 뒤 탭은 처음대로", order() == ["/Library", first, "/System"])
        p.selectTab(1)
        await wait(0.3)

        // 다른 칸으로 옮기기: 왼쪽 칸 [라이브러리, 처음 폴더, 시스템], 오른쪽 칸은 탭 하나
        w.panes.setLayout(.twoH)
        await wait(0.4)
        let left = w.panes.panes[0], right = w.panes.panes[1]
        while right.tabs.count > 1 { right.closeTab(right.tabs.count - 1) }
        let other = right.tab.path
        left.debugTabStrip.debugNoMotion = true
        right.debugTabStrip.debugNoMotion = true
        left.selectTab(2)
        left.tab.stop = .compact
        left.go("/System/Library")
        await wait(0.4)
        func lefts() -> [String] { left.tabs.map(\.path) }
        func rights() -> [String] { right.tabs.map(\.path) }
        let rs = right.debugTabStrip
        check("탭 끌기: 준비 (두 칸)", lefts() == ["/Library", first, "/System/Library"] && rights() == [other])

        w.panes.debugDragTab(pane: 0, tab: 2, to: 1, x: dropX(rs, skip: nil, after: 0), hold: true)
        check("탭 끌기: 다른 칸의 탭 줄 위에서는 그 줄에 빈자리가 생김",
              rs.debugDragGoals == [rs.slotRect(0).minX + w.panes.tabCard.frame.width + rs.dragGap] && rs.debugDragSkip == nil && left.debugTabStrip.debugDragSkip == 2)
        w.panes.debugDropTab()
        check("탭 끌기: 다른 칸의 탭 줄에 놓으면 그 자리로 옮기고 그 칸이 지금 칸",
              lefts() == ["/Library", first] && rights() == ["/System/Library", other] && right.current == 0 && w.panes.active === right)
        check("탭 끌기: 옮긴 탭은 방문 기록과 보기를 지닌 채로", right.tab.back == ["/System"] && right.tab.stop == .compact)
        check("탭 끌기: 탭을 보낸 칸은 남은 탭을 보임", left.current == 1 && left.tab.path == first)
        check("탭 끌기: 놓은 뒤 두 줄 모두 제자리", w.panes.tabCard.isHidden && left.debugTabStrip.debugDragGoals == nil && right.debugTabStrip.debugDragGoals == nil)
        await wait(0.4)
        // 느린 맥에서는 읽는 데 더 걸린다 (자동 빌드의 Rosetta에서 0.4초를 넘었다): 다 읽을 때까지 기다린다
        for _ in 0..<50 where right.tab.loading { await wait(0.1) }
        check("탭 끌기: 옮긴 탭의 폴더를 받은 칸이 읽음", (right.tab.listing?.count ?? 0) > 0)

        w.panes.debugDragTab(pane: 0, tab: 0, to: 1, x: 0, onList: true)
        check("탭 끌기: 다른 칸의 목록 위에 놓으면 그 칸의 맨 뒤로", lefts() == [first] && rights() == ["/System/Library", other, "/Library"] && right.current == 2)
        // 탭이 늘면 칩이 줄 수 있다: 지금 자리로 첫 칩과 둘째 칩 사이를 겨눈다
        w.panes.debugDragTab(pane: 0, tab: 0, to: 1, x: dropX(rs, skip: nil, after: 1))
        check("탭 끌기: 하나뿐인 탭은 남고 받는 칸에 같은 폴더가 새 탭으로",
              lefts() == [first] && rights() == ["/System/Library", first, other, "/Library"] && right.current == 1 && left.tabs[0] !== right.tabs[1])
        await wait(0.4)
        for _ in 0..<50 where right.tab.loading { await wait(0.1) }
        check("탭 끌기: 그 새 탭도 폴더를 읽음", (right.tab.listing?.count ?? 0) > 0 && (left.tab.listing?.count ?? 0) > 0)
        check("탭 끌기: 옮긴 화면이 저장할 화면에 그대로", w.panes.screen.panes.prefix(2).map { $0.tabs.count } == [1, 4])
        // 치운다
        while right.tabs.count > 1 { right.closeTab(0) }
        w.panes.setLayout(.one)
        await wait(0.3)
    }

    /// 탭 여러 개 고르기 (#159, Windows #220과 같은 규칙): ⌘·⇧+클릭, 함께 닫기, 탭 메뉴, 함께 끌기, 다른 칸으로 옮기기
    static func tabPickChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        // 규칙은 공용 코드 (Windows와 같다)
        check("탭 고르기 규칙: ⌘로 넣고 빼기, ⇧로 지금 탭부터 범위",
              TabPick.click(n: 5, active: 1, picked: [1], tab: 3, add: true, range: false) == [1, 3]
                  && TabPick.click(n: 5, active: 1, picked: [1, 3], tab: 3, add: true, range: false) == [1]
                  && TabPick.click(n: 5, active: 1, picked: [1, 4], tab: 3, add: false, range: true) == [1, 2, 3])
        check("탭 고르기 규칙: 닫은 뒤 지금 탭, 덩어리로 옮긴 차례",
              TabPick.activeAfterClose(n: 5, active: 1, closing: [1, 2, 3]) == 1 && TabPick.activeAfterClose(n: 3, active: 0, closing: [0, 1, 2]) == nil
                  && TabPick.movedOrder(n: 5, picked: [1, 3], at: 5) == [0, 2, 4, 1, 3])

        w.panes.setLayout(.one)
        await wait(0.3)
        let p = w.panes.active
        while p.tabs.count > 1 { p.closeTab(p.tabs.count - 1) }
        let first = p.tab.path
        for path in ["/Library", "/System", "/usr"] { p.newTab(path: path) }
        p.selectTab(0)
        await wait(0.4)
        let strip = p.debugTabStrip
        strip.debugNoMotion = true
        func order() -> [String] { p.tabs.map(\.path) }
        let all = [first, "/Library", "/System", "/usr"]
        check("탭 고르기: 준비 (탭 넷, 지금 탭은 첫째)", order() == all && p.current == 0 && p.pickedTabs == [0])

        strip.debugClick(2, mods: .command)
        check("탭 고르기: ⌘+클릭으로 넣음, 지금 탭은 그대로", p.pickedTabs == [0, 2] && p.current == 0 && strip.picked == [0, 2])
        strip.debugClick(2, mods: .command)
        check("탭 고르기: 다시 ⌘+클릭하면 뺌", p.pickedTabs == [0] && strip.picked.isEmpty)
        strip.debugClick(0, mods: .command)
        check("탭 고르기: 지금 탭은 ⌘+클릭으로 빼지 못함", p.pickedTabs == [0])
        strip.debugClick(3, mods: .shift)
        check("탭 고르기: ⇧+클릭은 지금 탭부터 누른 탭까지", p.pickedTabs == [0, 1, 2, 3] && p.current == 0)
        strip.debugClick(2)
        check("탭 고르기: 고른 탭을 그냥 누르고 떼면 그 탭 하나로", p.current == 2 && p.pickedTabs == [2] && strip.picked.isEmpty)

        // 함께 닫기와 하나씩 다시 열기
        p.selectTab(0)
        strip.debugClick(2, mods: .command)
        strip.debugClick(3, mods: .command)
        check("탭 고르기: 셋 고름", p.pickedTabs == [0, 2, 3])
        p.closeTabOrPicked()
        check("탭 고르기: ⌘W는 고른 탭을 모두 닫고 남은 탭이 지금 탭", order() == ["/Library"] && p.current == 0 && p.pickedTabs == [0])
        for _ in 0 ..< 3 { p.reopenClosedTab() }
        await wait(0.3)
        check("탭 고르기: 닫은 탭은 하나씩 있던 자리에 다시 열림", order() == all)

        // 탭 메뉴: 고른 탭을 누르면 고른 탭 닫기·나머지 탭 닫기
        func titles(_ m: NSMenu?) -> [String] { m?.items.map { $0.isSeparatorItem ? "-" : $0.title } ?? [] }
        func run(_ m: NSMenu?, _ title: String) {
            guard let m, let i = m.items.firstIndex(where: { $0.title == title }) else { return }
            m.performActionForItem(at: i)
        }
        p.selectTab(1)
        strip.debugClick(3, mods: .command)
        check("탭 고르기 메뉴: 고르지 않은 탭은 예전 줄", Array(titles(p.tabMenu(0)).prefix(2)) == ["닫기", "다른 탭 모두 닫기"])
        // 메뉴는 연 것 하나로 한다 (고른 탭은 메뉴를 열 때의 것)
        let menu = p.tabMenu(3)
        check("탭 고르기 메뉴: 고른 탭을 누르면 '고른 탭 2개 닫기'·'나머지 탭 닫기'",
              Array(titles(menu).prefix(2)) == ["고른 탭 2개 닫기", "나머지 탭 닫기"] && !titles(menu).contains { $0.hasSuffix("칸으로 옮기기") })
        run(menu, "나머지 탭 닫기")
        check("탭 고르기 메뉴: 나머지 탭 닫기는 고른 탭만 남김", order() == ["/Library", "/usr"] && p.tab.path == "/Library" && p.pickedTabs == [0, 1])
        p.reopenClosedTab()
        p.reopenClosedTab()
        p.selectTab(0)
        await wait(0.3)
        check("탭 고르기: 다시 연 뒤 처음 차례", order() == all && p.pickedTabs == [0])

        // 함께 끌기: 첫째·셋째를 잡고 맨 뒤로
        strip.debugClick(2, mods: .command)
        w.panes.debugDragTab(pane: 0, tab: 2, to: 0, x: strip.slotRect(3).maxX + 60, hold: true)
        check("탭 고르기 끌기: 카드에 개수 배지 2, 함께 끄는 탭은 줄에서 접힘",
              w.panes.tabCard.debugBadge == "2" && strip.debugDragSkip == 2 && strip.debugDragFold == [0, 2])
        w.panes.debugDropTab()
        check("탭 고르기 끌기: 한 덩어리로 맨 뒤에, 지금 탭과 고른 것은 그대로",
              order() == ["/Library", "/usr", first, "/System"] && p.tab.path == first && p.pickedTabs == [2, 3] && w.panes.tabCard.isHidden)
        w.panes.debugDragTab(pane: 0, tab: 3, to: 0, x: 0, onList: true)
        check("탭 고르기 끌기: 제 칸의 목록 위에 놓으면 그대로", order() == ["/Library", "/usr", first, "/System"] && p.pickedTabs == [2, 3])
        while p.tabs.count > 1 { p.closeTab(p.tabs.count - 1) }
        p.go(first)
        for path in ["/Library", "/System", "/usr"] { p.newTab(path: path) }
        p.selectTab(0)
        await wait(0.4)

        // 다른 칸으로: 화면 나누기를 바꾸면 고른 것이 풀리고, 메뉴의 '2번 칸으로 옮기기'는 고른 탭을 모두 보낸다
        strip.debugClick(1, mods: .command)
        w.panes.setLayout(.twoH)
        await wait(0.4)
        let left = w.panes.panes[0], right = w.panes.panes[1]
        check("탭 고르기: 화면 나누기를 바꾸면 풀림", left.pickedTabs == [left.current])
        while right.tabs.count > 1 { right.closeTab(right.tabs.count - 1) }
        let other = right.tab.path
        w.panes.paneDidActivate(left)
        left.selectTab(1)
        left.debugTabStrip.debugClick(2, mods: .command)
        let moveMenu = left.tabMenu(2)
        check("탭 고르기 메뉴: 칸이 둘이면 '2번 칸으로 옮기기'", titles(moveMenu).contains("2번 칸으로 옮기기") && !titles(moveMenu).contains("1번 칸으로 옮기기"))
        run(moveMenu, "2번 칸으로 옮기기")
        await wait(0.4)
        check("탭 고르기: 고른 탭이 모두 그 칸의 맨 뒤로, 그 칸이 지금 칸",
              left.tabs.map(\.path) == [first, "/usr"] && right.tabs.map(\.path) == [other, "/Library", "/System"] && w.panes.active === right)
        check("탭 고르기: 옮긴 탭은 고른 채로, 지금 탭이던 것이 지금 탭", right.tab.path == "/Library" && right.pickedTabs == [1, 2])
        w.panes.paneDidActivate(left)
        check("탭 고르기: 다른 칸으로 가면 앞 칸에서 고른 것은 풀림", right.pickedTabs == [right.current] && w.panes.active === left)

        // 칸의 탭을 모두 골라 닫으면 시작 화면 탭 하나가 남는다
        left.selectTab(0)
        left.debugTabStrip.debugClick(1, mods: .shift)
        left.closeTabOrPicked()
        check("탭 고르기: 칸의 탭을 모두 닫으면 시작 화면 탭 하나", left.tabs.count == 1 && left.tab.isStart)
        // 치운다
        left.reopenClosedTab()
        while left.tabs.count > 1 { left.closeTab(left.tabs.count - 1) }
        while right.tabs.count > 1 { right.closeTab(right.tabs.count - 1) }
        w.panes.setLayout(.one)
        await wait(0.3)
        if w.panes.active.tab.isStart { w.panes.active.go(first) }
        await wait(0.3)
    }

    /// 끌어 놓기: 무엇을 할지 정하는 규칙과, 놓은 뒤의 옮기기·되돌리기 (임시 폴더에서만. 실제로 마우스로 끄는 것은 해 보지 못한다)
    static func dragDropChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("drop")
        defer { try? FileManager.default.removeItem(atPath: demo) }
        let fm = FileManager.default
        let p = w.panes.active
        func at(_ rel: String) -> String { (demo as NSString).appendingPathComponent(rel.decomposedStringWithCanonicalMapping) }
        let memo = at("문서/회의록.md"), docs = at("문서"), work = at("업무"), photos = at("사진")
        typealias Plan = PaneViewController
        check("끌어 놓기: 같은 디스크의 다른 폴더로는 옮기기", Plan.dropPlan(paths: [memo], to: work, copyOnly: false).map { $0.move && $0.paths == [memo] } == true)
        check("끌어 놓기: ⌥를 누르면 복사", Plan.dropPlan(paths: [memo], to: work, copyOnly: true).map { !$0.move } == true)
        check("끌어 놓기: 제자리에 옮기기는 하지 않음 (⌥ 복사는 됨)",
              Plan.dropPlan(paths: [memo], to: docs, copyOnly: false) == nil && Plan.dropPlan(paths: [memo], to: docs, copyOnly: true) != nil)
        check("끌어 놓기: 폴더를 자기 자신이나 자기 안에 넣지 않음",
              Plan.dropPlan(paths: [photos], to: photos, copyOnly: true) == nil && Plan.dropPlan(paths: [photos], to: at("사진/제주"), copyOnly: false) == nil)

        p.go(demo)
        await wait(0.5)
        let names = p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? []
        let workRow = names.firstIndex(of: "업무")
        check("끌어 놓기: 줄을 끌 수 있고, 폴더 줄 위는 그 폴더·그 밖은 지금 폴더",
              p.dragItem(row: 0) != nil && workRow.map { p.dropFolder(onRow: $0) == work } == true && p.dropFolder(onRow: nil) == demo)
        // 끄는 그림은 줄 전체가 아니라 작은 조각이고, 포인터에서 한 줄 아래에 있어 가리키는 줄을 덮지 않는다
        if let l = p.tab.listing, l.count > 0 {
            let chip = DragChip.image(l[0], appearance: p.view.effectiveAppearance).size
            let spot = DragChip.frame(size: chip, pointer: NSPoint(x: 100, y: 100), index: 0)
            check("끌어 놓기: 끄는 그림은 작은 조각이고 포인터가 가리키는 줄을 덮지 않음",
                  chip.width <= DragChip.maxWidth && chip.height == Tok.row && spot.minX > 100 && spot.minY >= 100 + Tok.row)
        }
        func settle(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<30 {
                if FileDesk.shared.busy == 0 && ok() { return true }
                await wait(0.1)
            }
            return ok()
        }
        let moved = (work as NSString).appendingPathComponent("회의록.md")
        p.drop(paths: [memo], to: work, move: true)
        check("끌어 놓기: 폴더 줄 위에 놓으면 그 폴더로 옮김", await settle { fm.fileExists(atPath: moved) && !fm.fileExists(atPath: memo) } && p.tab.path == demo)
        check("끌어 놓기: 되돌리기 메뉴는 '옮기기 실행 취소'", FileDesk.shared.undoName == "옮기기")
        p.undoFileOp()
        check("끌어 놓기: ⌘Z로 원래 자리로", await settle { fm.fileExists(atPath: memo) && !fm.fileExists(atPath: moved) })

        // 탭 위에 놓기: 둘째 탭(업무)을 열어 두고 첫 탭(시험 폴더)에서 끌어 온다
        p.newTab(path: work)
        await wait(0.4)
        p.selectTab(0)
        await wait(0.3)
        let strip = p.debugTabStrip
        check("탭에 놓기: 다른 폴더의 탭 위는 옮기기, 그 탭을 강조", strip.debugDragOver([memo], tab: 1) == .move && strip.drops.hot == 1)
        check("탭에 놓기: 탭 밖으로 나가면 강조가 꺼짐", strip.debugDragOver([memo], tab: nil).isEmpty && strip.drops.hot == nil)
        check("탭에 놓기: 제 폴더의 탭·자기 안으로는 놓지 못하고 강조도 없음",
              strip.debugDragOver([docs], tab: 0).isEmpty && strip.debugDragOver([work], tab: 1).isEmpty && strip.drops.hot == nil)
        _ = strip.debugDragOver([memo], tab: 1)
        let tabTook = strip.debugDrop([memo], tab: 1)
        let tabMoved = await settle { fm.fileExists(atPath: moved) && !fm.fileExists(atPath: memo) }
        check("탭에 놓기: 놓으면 그 탭의 폴더로 옮기고 지금 탭은 그대로", tabTook && tabMoved && p.current == 0 && strip.drops.hot == nil)
        p.undoFileOp()
        _ = await settle { fm.fileExists(atPath: memo) }
        p.closeTab(1)

        // 경로 조각 위에 놓기: 문서 폴더에 들어가 위 폴더(시험 폴더) 조각에 놓는다
        p.go(docs)
        await wait(0.5)
        let bar = p.debugPathBar
        let upper = bar.crumbs.firstIndex { $0.path == demo } ?? -1
        let here = bar.crumbs.count - 1
        let lifted = (demo as NSString).appendingPathComponent("회의록.md")
        let overUpper = upper >= 0 ? bar.debugDragOver([memo], crumb: upper) : []
        check("경로 막대에 놓기: 위 폴더 조각은 옮기기, 그 조각을 강조", overUpper == .move && bar.drops.hot == upper)
        check("경로 막대에 놓기: 지금 폴더 조각은 놓지 못함", bar.debugDragOver([memo], crumb: here).isEmpty && bar.drops.hot == nil)
        let barTook = upper >= 0 && bar.debugDrop([memo], crumb: upper)
        let barMoved = await settle { fm.fileExists(atPath: lifted) && !fm.fileExists(atPath: memo) }
        check("경로 막대에 놓기: 놓으면 위 폴더로 옮김", barTook && barMoved && p.tab.path == docs)
        p.undoFileOp()
        check("경로 막대에 놓기: ⌘Z로 원래 자리로", await settle { fm.fileExists(atPath: memo) && !fm.fileExists(atPath: lifted) })

        // 경로 줄의 이동 단추 (Windows와 같다: 뒤로·앞으로·위로·새로 고침)
        check("경로 줄: 이동 단추가 칸의 이동 상태를 따름", bar.backButton.isEnabled == p.canGoBack && !bar.forwardButton.isEnabled && bar.upButton.isEnabled)
        bar.backButton.performClick(nil)
        check("경로 줄: 뒤로 단추", await settle { p.tab.path == demo })
        bar.forwardButton.performClick(nil)
        check("경로 줄: 앞으로 단추", await settle { p.tab.path == docs })
        bar.upButton.performClick(nil)
        check("경로 줄: 위로 단추 (온 폴더를 고름)", await settle { p.tab.path == demo && p.selectedItems.map(\.name) == [(docs as NSString).lastPathComponent] })
        FileClipboard.writeText("")
        bar.copyButton.performClick(nil)
        check("경로 줄: 경로 복사 단추는 지금 폴더의 경로", FileClipboard.board.string(forType: .string) == demo)
        p.go(docs)
        _ = await settle { p.tab.path == docs && p.tab.listing != nil }

        // 좁은 칸의 깊은 경로: 조각이 경로 자리를 넘지 않는다 (앞을 "…" 하나로 접는다: 공용 계산 crumb_layout)
        let narrow = PathBar(frame: NSRect(x: 0, y: 0, width: 300, height: Tok.pathH))
        narrow.crumbs = (0..<12).map { PathBar.Crumb(title: "폴더 \($0)", path: "/깊은/\($0)", icon: NSImage()) }
        let shown = narrow.debugCrumbFrames.filter { $0.width > 0 }
        check("경로 줄: 좁으면 앞 조각부터 빼고 마지막 조각은 남김",
              shown.count < 12 && (narrow.debugCrumbFrames.last?.width ?? 0) > 0 && narrow.debugCrumbFrames.first?.width == 0)
        check("경로 줄: 조각이 경로 자리(경로 복사 단추 앞)를 넘지 않음", shown.allSatisfy { $0.maxX <= narrow.debugCrumbLimit })
        let ell = narrow.debugEllipsis, firstShown = shown.first ?? .zero
        check("경로 줄: 앞 조각을 빼면 맨 앞에 … 을 그리고 이름표에 온전한 경로", ell.width > 0 && ell.maxX <= firstShown.minX && narrow.toolTip?.isEmpty == false)
        var wentTo = ""
        narrow.onCrumb = { wentTo = $0 }
        let firstIndex = narrow.debugCrumbFrames.firstIndex { $0.width > 0 } ?? 0
        check("경로 줄: … 을 누르면 보이는 첫 조각의 바로 앞 폴더로", narrow.debugPressEllipsis() && wentTo == "/깊은/\(firstIndex - 1)")
        let wide = PathBar(frame: NSRect(x: 0, y: 0, width: 900, height: Tok.pathH))
        wide.crumbs = (0..<3).map { PathBar.Crumb(title: "폴더 \($0)", path: "/깊은/\($0)", icon: NSImage()) }
        check("경로 줄: 다 들어가면 … 도 이름표도 없음", wide.debugEllipsis.width == 0 && wide.toolTip == nil)

        // 사이드바 줄 위에 놓기: 시험 폴더의 업무 폴더와 파일 하나를 고정한 곳에 둔다 (실제 폴더는 건드리지 않는다)
        let sheet = at("문서/2026 주간보고.xlsx")
        w.debugSetPins([SideItem(name: "업무", path: work, isDir: true), SideItem(name: "주간보고", path: sheet, isDir: false)])
        let side = w.sidebar
        let workSide = side.debugRow(path: work) ?? -1, fileSide = side.debugRow(path: sheet) ?? -1
        check("사이드바에 놓기: 폴더 줄 위는 옮기기", workSide > 0 && side.debugDragOver([memo], row: workSide) == .move)
        check("사이드바에 놓기: 구역 이름·파일 줄·제 폴더에는 놓지 못함",
              side.debugDragOver([memo], row: 0).isEmpty && fileSide > 0 && side.debugDragOver([memo], row: fileSide).isEmpty && side.debugDragOver([work], row: workSide).isEmpty)
        check("사이드바에 놓기: 놓을 줄을 강조하고, 벗어나면 꺼짐", side.debugDropLit(row: workSide, on: true) && !side.debugDropLit(row: workSide, on: false))
        let sideTook = side.debugDrop([memo], row: workSide)
        let sideMoved = await settle { fm.fileExists(atPath: moved) && !fm.fileExists(atPath: memo) }
        check("사이드바에 놓기: 놓으면 그 폴더로 옮기고 지금 칸에 알림", sideTook && sideMoved && p.toast.text == "1개를 옮겼어요" && p.tab.path == docs)
        p.undoFileOp()
        check("사이드바에 놓기: ⌘Z로 원래 자리로", await settle { fm.fileExists(atPath: memo) && !fm.fileExists(atPath: moved) })
        w.debugSetPins(nil)
        p.go(NSHomeDirectory())
        await wait(0.3)
    }

    /// 파일 작업: 새 폴더와 이름 고치기 칸, 이름 바꾸기, 복사·붙여넣기(번호 붙이기), 휴지통(가짜), 되돌리기, 쓸 수 없는 이름 알림
    static func fileOpsChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("ops")
        defer {
            try? FileManager.default.removeItem(atPath: demo)
            try? FileManager.default.removeItem(atPath: (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-fake-trash-\(getpid())"))
        }
        let p = w.panes.active
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        func selected() -> [String] { p.selectedItems.map { $0.name.precomposedStringWithCanonicalMapping } }
        /// 작업이 끝나고 다시 읽을 때까지 (길어도 3초)
        func settle(_ ok: () -> Bool = { true }) async -> Bool {
            for _ in 0..<30 {
                if FileDesk.shared.busy == 0 && !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        p.go(demo)
        _ = await settle()

        w.newFolder(nil)
        check("새 폴더: 만들고 이름 고치기 칸이 뜸", await settle { p.renaming != nil } && names().contains("새 폴더") && p.renaming?.field.stringValue == "새 폴더")
        p.renaming?.field.currentEditor()?.selectAll(nil)
        p.renaming?.field.currentEditor()?.insertText("앨범")
        p.renaming?.end(p.renaming?.field.stringValue)
        check("이름 고치기: 바꾸고 고름", await settle { names().contains("앨범") } && !names().contains("새 폴더") && selected() == ["앨범"])

        p.renameSelection()
        check("Return: 고른 항목의 이름 고치기 칸", p.renaming?.item.name.precomposedStringWithCanonicalMapping == "앨범")
        p.renaming?.end("a/b")
        check("쓸 수 없는 이름은 알리고 그대로 둠", await settle { p.toast.text.contains("/") } && names().contains("앨범"))
        check("하지 못한 알림은 닫을 때까지 남음", p.toast.isSticky && !p.toast.isHidden)
        check("되돌리기 단추: 이름 바꾸기 알림에는 없음", !p.toast.debugHasUndo)
        _ = p.toast.accessibilityPerformPress()
        await wait(0.4)
        check("알림을 누르면 닫힘", p.toast.isHidden)

        p.copy(nil)
        p.paste(nil)
        check("복사·붙여넣기: 같은 이름에는 번호", await settle { names().contains("앨범 2") } && selected() == ["앨범 2"] && p.toast.text.contains("1개를 복사했어요"))
        check("되돌리기 단추: 복사 알림에 붙음 (Windows와 같다)", p.toast.debugHasUndo && p.toast.undoButton.accessibilityRole() == .button)

        w.moveToTrash(nil)
        check("휴지통으로 이동 (시험은 가짜 휴지통)", await settle { !names().contains("앨범 2") } && p.toast.text == "1개를 휴지통으로 옮겼어요")
        check("잘된 알림은 저절로 사라지는 것", !p.toast.isSticky)
        check("되돌리기 단추: 휴지통 알림에 붙음", p.toast.debugHasUndo)
        let trashRev = FileDesk.shared.rev
        let undoItem = NSMenuItem(title: "실행 취소", action: #selector(PaneViewController.undo(_:)), keyEquivalent: "z")
        check("되돌리기 메뉴가 무엇을 되돌리는지 말함", p.validateMenuItem(undoItem) && undoItem.title == "휴지통으로 이동 실행 취소")
        check("되돌릴 수 있음", FileDesk.shared.canUndo)
        p.undo(nil)
        check("되돌리기: 휴지통에서 다시 꺼냄", await settle { names().contains("앨범 2") })
        check("되돌리기 단추: 되돌렸다는 알림에는 없음", !p.toast.debugHasUndo)
        p.undoFromToast(trashRev)
        await wait(0.3)
        check("되돌리기 단추: 알린 뒤로 다른 일(되돌리기)을 했으면 눌러도 되돌리지 않음", names().contains("앨범 2") && FileDesk.shared.busy == 0)
        p.undo(nil)
        check("되돌리기: 복사본을 휴지통으로", await settle { !names().contains("앨범 2") } && names().contains("앨범"))

        let dupItem = NSApp.mainMenu?.items.compactMap { $0.submenu?.items.first { $0.keyEquivalent == "d" && $0.keyEquivalentModifierMask == .command } }.first
        p.tab.selection = ["앨범"]
        p.loadCurrent()
        _ = await settle { selected() == ["앨범"] }
        check("복제: 파일 메뉴에 ⌘D, 고른 것이 있으면 켜짐", dupItem?.title == "복제" && dupItem.map { w.validateMenuItem($0) } == true)
        check("복제: 우클릭 메뉴에도 있음", p.contextMenu(row: p.selectedRows.first)?.items.contains { $0.title == "복제" } == true)
        if let dupItem { _ = NSApp.sendAction(dupItem.action!, to: w, from: dupItem) }
        check("복제: 같은 폴더에 번호를 붙여 만들고 고름", await settle { names().contains("앨범 2") } && selected() == ["앨범 2"] && p.toast.text == "1개를 복제했어요")
        check("복제: 되돌리기 메뉴 이름", p.validateMenuItem(undoItem) && undoItem.title == "복제 실행 취소")
        check("되돌리기 단추: 복제 알림에 붙음", p.toast.debugHasUndo)
        // 이번에는 알림의 되돌리기 단추로 되돌린다 (메뉴의 되돌리기는 위에서 봤다)
        p.toast.debugPressUndo()
        check("복제 되돌리기: 복제본만 휴지통으로", await settle { !names().contains("앨범 2") } && names().contains("앨범"))
        p.select(rows: [])
        check("복제: 고른 것이 없으면 꺼짐", dupItem.map { w.validateMenuItem($0) } == false)

        // 다시 실행 ⇧⌘Z: 방금 되돌린 복제를 다시 하고, 다시 되돌린다
        let redoItem = NSApp.mainMenu?.items.compactMap { $0.submenu?.items.first { $0.keyEquivalent == "z" && $0.keyEquivalentModifierMask == [.command, .shift] } }.first
        check("다시 실행: 편집 메뉴에 ⇧⌘Z, 무엇을 다시 하는지 말함", redoItem.map { p.validateMenuItem($0) } == true && redoItem?.title == "복제 실행 복귀" && redoItem?.action == #selector(PaneViewController.redo(_:)))
        p.redo(nil)
        check("다시 실행: 복제를 다시 하고 고름", await settle { names().contains("앨범 2") } && selected() == ["앨범 2"] && p.toast.text == "1개를 복제했어요")
        check("다시 실행: 더 할 것이 없으면 꺼지고 이름이 빠짐", redoItem.map { p.validateMenuItem($0) } == false && redoItem?.title == "실행 복귀")
        p.undo(nil)
        check("다시 실행한 것도 되돌림", await settle { !names().contains("앨범 2") } && FileDesk.shared.redoName == "복제")
        w.newFolder(nil)
        check("새 일을 하면 다시 실행할 것이 없음", await settle { p.renaming != nil } && FileDesk.shared.redoName == nil)
        p.renaming?.end(nil)
        p.undo(nil)
        _ = await settle { !names().contains("새 폴더") }

        // 숨기기·숨김 풀기 (#191, Windows와 같은 말): 파일 메뉴 ⌃⌘H, 우클릭, 알림과 되돌리기. 시험 폴더 안의 것만 바꾼다
        func finderHidden(_ path: String) -> Bool { (try? URL(fileURLWithPath: path).resourceValues(forKeys: [.isHiddenKey]))?.isHidden == true }
        let hideItem = NSApp.mainMenu?.items.compactMap { $0.submenu?.items.first { $0.action == #selector(MainWindowController.toggleHiddenItems(_:)) } }.first
        let hiddenWas = w.showHidden
        if hiddenWas { w.toggleHidden(nil) }
        check("숨기기: 파일 메뉴에 ⌃⌘H, 고른 것이 없어도 켜짐", hideItem?.keyEquivalent == "h" && hideItem?.keyEquivalentModifierMask == [.control, .command]
              && hideItem.map { w.validateMenuItem($0) } == true)
        w.toggleHiddenItems(nil)
        check("숨기기: 고른 것이 없으면 먼저 고르라고 알림", p.toast.text == "숨길 항목을 먼저 고르세요" && FileDesk.shared.busy == 0)
        let album = (demo as NSString).appendingPathComponent("앨범")
        p.tab.selection = ["앨범"]
        p.loadCurrent()
        _ = await settle { selected() == ["앨범"] }
        check("숨기기: 우클릭 메뉴에서 맨 위에 고정 아래, 메뉴 이름은 '숨기기'", hideItem.map { w.validateMenuItem($0) } == true && hideItem?.title == "숨기기"
              && p.contextMenu(row: p.selectedRows.first)?.items.contains { $0.title == "숨기기" } == true)
        w.toggleHiddenItems(nil)
        check("숨기기: Finder 숨김 표시가 켜지고 목록에서 빠지며 다시 보는 법을 알림", await settle { !names().contains("앨범") } && finderHidden(album)
              && p.toast.text == "1개를 숨겼어요 · ⇧⌘.로 보기")
        check("숨기기: 되돌리기 메뉴 이름과 알림의 되돌리기 단추", p.validateMenuItem(undoItem) && undoItem.title == "숨기기 실행 취소" && p.toast.debugHasUndo)
        p.undo(nil)
        check("숨기기 되돌리기: 다시 보임", await settle { names().contains("앨범") } && !finderHidden(album))
        p.redo(nil)
        _ = await settle { !names().contains("앨범") }
        w.toggleHidden(nil)
        p.tab.selection = ["앨범"]
        p.loadCurrent()
        _ = await settle { selected() == ["앨범"] }
        check("숨김 풀기: 고른 것이 모두 숨김이면 메뉴가 '숨김 풀기'", hideItem.map { w.validateMenuItem($0) } == true && hideItem?.title == "숨김 풀기"
              && p.contextMenu(row: p.selectedRows.first)?.items.contains { $0.title == "숨김 풀기" } == true)
        w.toggleHiddenItems(nil)
        check("숨김 풀기: 표시를 끄고 알림", await settle { !finderHidden(album) } && p.toast.text == "1개의 숨김을 풀었어요" && names().contains("앨범"))
        w.toggleHidden(nil)
        // 같은 폴더를 보는 옆 칸도 따라온다 (폴더 감시는 숨김 표시가 바뀐 것을 알리지 않는다)
        let layoutWas = w.panes.layout
        w.panes.setLayout(.twoH)
        let side = w.panes.panes[1]
        side.go(demo)
        func sideNames() -> [String] { side.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        _ = await settle { !side.tab.loading && sideNames().contains("앨범") }
        p.tab.selection = ["앨범"]
        p.loadCurrent()
        _ = await settle { selected() == ["앨범"] }
        w.toggleHiddenItems(nil)
        check("숨기기: 같은 폴더를 보는 옆 칸에서도 빠짐", await settle { !side.tab.loading && !sideNames().contains("앨범") } && finderHidden(album))
        p.undo(nil)
        _ = await settle { !finderHidden(album) }
        w.panes.setLayout(layoutWas)
        if w.showHidden != hiddenWas { w.toggleHidden(nil) }
        p.select(rows: [])

        // 새 폴더를 읽는 사이 다른 탭으로 가면: 거기에 같은 이름의 폴더가 있어도 그것의 이름 칸을 열지 않는다
        let elsewhere = (demo as NSString).appendingPathComponent("elsewhere")
        try? FileManager.default.createDirectory(atPath: elsewhere + "/새 폴더", withIntermediateDirectories: true)
        let (origin, originDir) = (p.tab, p.tab.path)
        p.newTab(path: elsewhere)
        _ = await settle { names().contains("새 폴더") }
        p.pendingRename = (origin, originDir, "새 폴더")
        p.reload()
        _ = await settle()
        check("새 폴더: 읽는 사이 다른 탭으로 가면 거기의 같은 이름을 고치지 않음", p.renaming == nil && p.pendingRename == nil)
        p.selectTab(p.current - 1)
        p.pendingRename = (origin, originDir, "새 폴더")
        p.selectTab(p.current + 1)
        check("새 폴더: 탭을 바꾸면 기다리던 이름 고치기를 버림", p.pendingRename == nil)
        p.closeTab(p.current)
        _ = await settle()

        // 오래 걸리는 복사: 진행을 보이고, Esc로 그만두면 한 것만 남는다 (작은 파일 2000개. 시험은 기다리지 않고 바로 보인다)
        let (many, into) = ((demo as NSString).appendingPathComponent("many"), (demo as NSString).appendingPathComponent("into"))
        try? FileManager.default.createDirectory(atPath: many, withIntermediateDirectories: true)
        try? FileManager.default.createDirectory(atPath: into, withIntermediateDirectories: true)
        let total = 2000
        let srcs = (0..<total).map { (many as NSString).appendingPathComponent("\($0).txt") }
        for s in srcs { FileManager.default.createFile(atPath: s, contents: Data("x".utf8)) }
        p.go(into)
        _ = await settle()
        let delay = FileDesk.progressDelay
        FileDesk.progressDelay = 0
        FileClipboard.write(srcs.map { URL(fileURLWithPath: $0) })
        p.paste(nil)
        var sawProgress = false
        for _ in 0..<200 where !sawProgress && FileDesk.shared.busy > 0 {
            sawProgress = p.toast.isProgress
            if !sawProgress { await wait(0.02) }
        }
        let shownText = p.toast.text
        check("진행: 오래 걸리는 복사는 몇 개째인지 보임", sawProgress && shownText.hasPrefix("복사하는 중 ") && shownText.hasSuffix("/\(total)") && !p.toast.isHidden)
        w.cancelOperation(nil)
        _ = await settle()
        let copied = (try? FileManager.default.contentsOfDirectory(atPath: into).count) ?? -1
        check("진행: Esc로 그만두면 한 것만 남고 알림", copied > 0 && copied < total && p.toast.text.contains("\(copied)개를 복사했어요 · 그만둬서 남은 \(total - copied)개는 하지 않았어요") && !p.toast.isProgress)
        p.undo(nil)
        let undone = await settle { ((try? FileManager.default.contentsOfDirectory(atPath: into).count) ?? -1) == 0 }
        check("진행: 그만둔 복사도 한 번에 되돌림", undone)
        FileDesk.progressDelay = delay
        FileClipboard.write([URL(fileURLWithPath: srcs[0])])
        p.paste(nil)
        _ = await settle { names().contains("0.txt") }
        // 끄려 할 때 파일 작업이 남아 있으면 다 끝난 뒤에 끈다
        check("끄기: 파일 작업이 없으면 바로", AppDelegate.quitGate { } == .terminateNow)
        let (quitInto, quitCount) = ((demo as NSString).appendingPathComponent("quit-into"), 300)
        try? FileManager.default.createDirectory(atPath: quitInto, withIntermediateDirectories: true)
        var quitSaw = -1
        FileDesk.shared.paste(into: quitInto, paths: Array(srcs.prefix(quitCount)), ids: Array(repeating: 0, count: quitCount), move: false) { _ in }
        let gate = AppDelegate.quitGate { quitSaw = (try? FileManager.default.contentsOfDirectory(atPath: quitInto).count) ?? -1 }
        _ = await settle { quitSaw >= 0 }
        check("끄기: 파일 작업이 남았으면 다 끝난 뒤에", gate == .terminateLater && quitSaw == quitCount && FileDesk.shared.busy == 0)
        check("진행: 금방 끝나는 일에는 진행을 보이지 않음", !p.toast.isProgress && p.toast.text == "1개를 복사했어요" && !w.panes.active.cancelFileOp())

        // 경로 복사 ⌥⌘C: 고른 것의 경로를 글자로 (한 줄에 하나), 고른 것이 없으면 지금 폴더
        let board = FileClipboard.board
        let pathItem = NSApp.mainMenu?.items.first { $0.title == "편집" }?.submenu?.items.first { $0.action == #selector(MainWindowController.copyPaths(_:)) }
        check("메뉴: 경로 복사 ⌥⌘C", pathItem?.keyEquivalent == "c" && pathItem?.keyEquivalentModifierMask == [.command, .option])
        p.select(rows: [])
        w.copyPaths(nil)
        check("경로 복사: 고른 것이 없으면 지금 폴더", board.string(forType: .string) == into && p.toast.text == "경로를 복사했어요: \(into)" && !FileClipboard.hasFiles)
        p.select(rows: [0])
        let one = p.selectedItems.first?.path ?? ""
        w.copyPaths(nil)
        check("경로 복사: 하나를 고르면 그 경로", !one.isEmpty && board.string(forType: .string) == one && p.toast.text == "경로를 복사했어요: \(one)")
        for n in ["가.txt", "나.txt"] { FileManager.default.createFile(atPath: (into as NSString).appendingPathComponent(n), contents: nil) }
        _ = await settle { names().contains("나.txt") }
        p.select(rows: IndexSet(0..<(p.tab.listing?.count ?? 0)))
        let all = p.selectedItems.map(\.path)
        w.copyPaths(nil)
        check("경로 복사: 여럿이면 한 줄에 하나", all.count == 3 && board.string(forType: .string) == all.joined(separator: "\n") && p.toast.text == "경로 3개를 복사했어요")
        let rowMenu = p.contextMenu(row: 0)?.items.map(\.title) ?? [], blankMenu = p.contextMenu(row: nil)?.items.map(\.title) ?? []
        check("우클릭: 고른 것과 빈 곳 둘 다 경로 복사", rowMenu.contains("경로 복사") && blankMenu.contains("경로 복사"))

        // 작업 막대의 새 폴더 단추: 메뉴의 새 폴더와 같은 일 (폴더가 생기고 이름 칸이 뜬다)
        let nf = w.panes.workbar.newFolderButton
        if nf.isEnabled, let act = nf.action {
            NSApp.sendAction(act, to: nf.target, from: nf)
            check("작업 막대: 새 폴더 단추를 누르면 폴더가 생기고 이름 칸이 뜸", await settle { p.renaming != nil } && names().contains("새 폴더"))
            p.renaming?.end(nil)
            p.undo(nil)
            _ = await settle { !names().contains("새 폴더") }
        } else {
            check("작업 막대: 새 폴더 단추를 누르면 폴더가 생기고 이름 칸이 뜸", false)
        }

        p.go(NSHomeDirectory())
        _ = await settle()
    }

    /// 목록 자리 안내: 빈 폴더와 숨김 파일만 든 폴더를 다르게 알린다 (Windows와 같은 말)
    static func emptyNoticeChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let fm = FileManager.default
        let root = (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-empty-\(getpid())")
        defer { try? fm.removeItem(atPath: root) }
        let empty = root + "/빈", hiddenOnly = root + "/숨김만"
        try? fm.createDirectory(atPath: empty, withIntermediateDirectories: true)
        try? fm.createDirectory(atPath: hiddenOnly, withIntermediateDirectories: true)
        fm.createFile(atPath: hiddenOnly + "/.설정", contents: Data("x".utf8))
        let p = w.panes.active
        let hiddenBefore = w.showHidden
        if hiddenBefore { w.toggleHidden(nil) }
        func arrive(_ path: String) async -> Bool {
            for _ in 0..<30 {
                if p.tab.path == path && p.tab.listing != nil && !p.tab.loading { return true }
                await wait(0.1)
            }
            return false
        }
        p.go(empty)
        check("목록 안내: 빈 폴더", await arrive(empty) && p.debugMessage == "폴더가 비어 있어요")
        p.go(hiddenOnly)
        check("목록 안내: 숨김 파일만 든 폴더는 비어 있다고 하지 않음", await arrive(hiddenOnly) && p.debugMessage == "숨김 항목만 있어요")
        // 작업 막대의 숨김 항목 단추로 켠다 (메뉴의 숨김 파일 보기와 같은 일)
        let eye = w.panes.workbar.hiddenButton
        check("작업 막대: 숨김 항목 단추는 꺼진 모습", !eye.isOn)
        if let act = eye.action { NSApp.sendAction(act, to: eye.target, from: eye) }
        check("작업 막대: 누르면 숨김 파일 보기가 켜지고 단추도 켜진 모습", w.showHidden && eye.isOn)
        var shown = false
        for _ in 0..<30 where !shown {
            await wait(0.1)
            shown = p.tab.listing?.count == 1 && p.debugMessage == nil
        }
        check("목록 안내: 숨김 파일을 보이면 안내가 사라짐", shown)
        if w.showHidden != hiddenBefore { w.toggleHidden(nil) }
        p.go(NSHomeDirectory())
        _ = await arrive(NSHomeDirectory())
    }

    /// 탭의 우클릭 메뉴 (Windows #164와 같은 줄): 누른 탭으로 바꾸지 않고, 쓸 수 없는 줄은 뺀다
    static func tabMenuChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let p = w.panes.active
        let start = p.tab.path
        let places = ["/Applications", "/Library", "/System", "/usr"]
        // 탭 넷: 앞의 탭 (지금 폴더) + /Applications, /Library, /System. 지금 탭은 /Library(2)
        for path in places.prefix(3) { p.newTab(path: path) }
        p.selectTab(2)
        await wait(0.3)
        func titles(_ m: NSMenu?) -> [String] { m?.items.map { $0.isSeparatorItem ? "-" : $0.title } ?? [] }
        func run(_ m: NSMenu?, _ title: String) {
            guard let m, let i = m.items.firstIndex(where: { $0.title == title }) else { return }
            m.performActionForItem(at: i)
        }
        let n = p.tabs.count
        check("탭 메뉴: 준비 (탭 넷, 지금 탭은 셋째)", n == 4 && p.current == 2 && p.tab.path == "/Library")
        let mid = p.tabMenu(1)
        let reopenLine = p.canReopenTab ? ["-", "닫은 탭 다시 열기"] : []
        check("탭 메뉴: 닫기·다른 탭 모두 닫기·오른쪽 탭 닫기·모두 닫기 | 경로 복사·이 공간에 고정",
              titles(mid) == ["닫기", "다른 탭 모두 닫기", "오른쪽 탭 닫기", "모두 닫기"] + reopenLine + ["-", "경로 복사", "이 공간에 고정"])
        check("탭 메뉴: 닫기에 ⌘W", mid?.items.first?.keyEquivalent == "w" && mid?.items.first?.keyEquivalentModifierMask == .command)
        check("탭 메뉴: 마지막 탭에는 오른쪽 탭 닫기가 없음", !titles(p.tabMenu(3)).contains("오른쪽 탭 닫기"))
        check("탭 메뉴: 메뉴를 열어도 지금 탭은 그대로", p.current == 2)
        let clicked = p.debugRightClickTab(1)
        check("탭 메뉴: 탭 줄에서 오른쪽 단추를 누르면 그 탭의 메뉴", titles(clicked) == titles(mid)
              && (clicked?.items.last?.representedObject as? PaneTab) === p.tabs[1] && p.current == 2)

        // 경로 복사: 누른 탭의 폴더 (지금 탭이 아니어도)
        run(p.tabMenu(1), "경로 복사")
        check("탭 메뉴: 경로 복사는 누른 탭의 폴더", FileClipboard.board.string(forType: .string) == "/Applications"
              && p.toast.text == "경로를 복사했어요: /Applications" && p.current == 2)

        // 오른쪽 탭 닫기: 누른 탭(1) 오른쪽의 둘이 닫히고, 지금 탭(2)이 닫혔으니 누른 탭이 지금 탭
        run(p.tabMenu(1), "오른쪽 탭 닫기")
        await wait(0.2)
        check("탭 메뉴: 오른쪽 탭 닫기 (지금 탭이 닫히면 누른 탭으로)", p.tabs.map(\.path) == [start, "/Applications"] && p.current == 1)
        check("탭 메뉴: 닫은 뒤 다시 열기 줄이 생김", titles(p.tabMenu(0)).contains("닫은 탭 다시 열기"))
        run(p.tabMenu(0), "닫은 탭 다시 열기")
        run(p.tabMenu(0), "닫은 탭 다시 열기")
        await wait(0.2)
        check("탭 메뉴: 닫은 탭을 하나씩 있던 자리에 다시 엶", p.tabs.map(\.path) == [start, "/Applications", "/Library", "/System"])

        // 다른 탭 모두 닫기: 누른 탭만 남고 그 탭이 지금 탭
        p.selectTab(0)
        run(p.tabMenu(2), "다른 탭 모두 닫기")
        await wait(0.2)
        check("탭 메뉴: 다른 탭 모두 닫기 (누른 탭만 남아 지금 탭)", p.tabs.map(\.path) == ["/Library"] && p.current == 0)
        let one = titles(p.tabMenu(0))
        // 모두 닫기는 남는다: 시작 화면 탭 하나로 바꾼다 (Windows와 같다)
        check("탭 메뉴: 탭이 하나면 닫는 줄은 모두 닫기만", !one.contains("닫기") && !one.contains("다른 탭 모두 닫기") && one.first == "모두 닫기"
              && one.dropFirst().first == "-" && one.contains("닫은 탭 다시 열기"))

        // 이 공간에 고정: 고정만 하고, 이미 있으면 알린다 (임시 설정 폴더에만 쓴다)
        let pinnedBefore = w.store.isPinned("/Library")
        if pinnedBefore { w.togglePins([("/Library", true)]) }
        run(p.tabMenu(0), "이 공간에 고정")
        check("탭 메뉴: 이 공간에 고정", w.store.isPinned("/Library") && p.toast.text == "‘\(Fmt.displayName("/Library"))’ 고정했어요")
        run(p.tabMenu(0), "이 공간에 고정")
        check("탭 메뉴: 이미 고정돼 있으면 알리고 풀지 않음", w.store.isPinned("/Library") && p.toast.text == "이미 이 공간에 고정돼 있어요")
        if !pinnedBefore { w.togglePins([("/Library", true)]) }

        // 처음처럼: 시작 폴더 탭 하나
        p.go(start)
        await wait(0.3)
        p.toast.hide()
    }

    /// 새 탭 시작 화면 (Windows와 같다): ⌘T가 여는 곳, 고정한 폴더·최근 위치·위치 칸, 키·거르기·열기, 모두 닫기, 사이드바에서 채우기
    /// 칸이 둘일 때의 시작 화면: 키보드를 받으면 그 칸이 지금 칸이 되고, Tab·⇧Tab은 칸을 옮긴다 (목록과 같다)
    static func startPaneChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        func key(_ chars: String, _ code: UInt16, _ mods: NSEvent.ModifierFlags) -> NSEvent {
            NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: mods, timestamp: 0, windowNumber: w.window?.windowNumber ?? 0,
                             context: nil, characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code)!
        }
        w.setLayout({ let i = NSMenuItem(); i.tag = PaneLayout.twoH.rawValue; return i }())
        await wait(0.3)
        let panes = w.panes.shown
        guard panes.count == 2 else { return check("시작 화면 두 칸: 칸이 둘", false) }
        panes[0].focus()
        await wait(0.1)
        let second = panes[1]
        second.addTab()
        await wait(0.2)
        check("시작 화면 두 칸: 다른 칸의 +로 연 시작 화면이 키보드를 받으면 그 칸이 지금 칸 (⌘W·⌘T가 그 칸에 간다)",
              second.tab.isStart && w.window?.firstResponder === second.startView && w.panes.activeIndex == 1)
        second.startView.keyDown(with: key("\t", 48, []))
        check("시작 화면 두 칸: Tab은 다음 칸 (목록과 같다)", w.panes.activeIndex == 0)
        w.panes.active.table.keyDown(with: key("\t", 48, []))
        await wait(0.1)
        second.startView.keyDown(with: key("\u{19}", 48, [.shift]))
        check("시작 화면 두 칸: ⇧Tab은 이전 칸", w.panes.activeIndex == 0)
        second.closeTab()
        await wait(0.2)
        w.setLayout({ let i = NSMenuItem(); i.tag = PaneLayout.one.rawValue; return i }())
        await wait(0.3)
    }

    static func startChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let p = w.panes.active
        let orig = p.tab.path
        let demo = makeDemoFolder("start")
        defer { try? FileManager.default.removeItem(atPath: demo) }
        let sv = p.startView
        func titles(_ m: NSMenu?) -> [String] { m?.items.map { $0.isSeparatorItem ? "-" : $0.title } ?? [] }
        func run(_ m: NSMenu?, _ title: String) {
            guard let m, let i = m.items.firstIndex(where: { $0.title == title }) else { return }
            m.performActionForItem(at: i)
        }
        func settle() async { for _ in 0..<30 where p.tab.loading { await wait(0.1) } }

        check("시작 화면: 새 탭을 여는 곳의 기본은 시작 화면 (세션 newtab2, Windows와 같다)", w.store.newTabPlace == PaneTab.startPath)
        // 설정이 '지금 폴더'(::same)면 새 탭은 지금 폴더 (nil을 시작 화면으로 바꾸지 않는다)
        let place = w.panes.newTabPlace
        w.panes.newTabPlace = { nil }
        p.addTab()
        await wait(0.2)
        check("시작 화면: 새 탭 설정이 지금 폴더면 ⌘T·+는 지금 폴더를 엶", p.tab.path == orig && !p.tab.isStart)
        p.closeTab()
        await wait(0.2)
        w.panes.newTabPlace = place
        let before = p.tabs.count
        w.newTab(nil)
        await wait(0.2)
        check("시작 화면: ⌘T가 시작 화면 탭을 엶 (이름 '새 탭')", p.tabs.count == before + 1 && p.tab.isStart && p.tab.title == "새 탭"
              && p.debugTabStrip.items[p.current].title == "새 탭")
        check("시작 화면: 목록 대신 보이고 경로 조각·개수·보기 단추가 없음, 위로 갈 수 없음",
              !sv.isHiddenOrHasHiddenAncestor && p.table.isHiddenOrHasHiddenAncestor && p.debugPathBar.crumbs.isEmpty && p.debugStatus.isEmpty && !p.canGoUp)
        check("시작 화면: 키보드를 받음", p.view.window?.firstResponder === sv)
        check("시작 화면: 찾기는 폴더로 보지 않음 (좁혀 찾기의 안내는 새 탭)", w.search.currentFolder?() == nil && w.search.onStart()
              && SearchController.outsideText(nil, start: true).hasPrefix("새 탭은"))
        let home = NSHomeDirectory()
        check("시작 화면: 고정한 곳 카드 (즐겨찾기가 없으면 맥의 기본 폴더들)", sv.items.contains { $0.kind == .place && $0.path == home })
        check("시작 화면: 위치 칸에 디스크와 남은 자리", sv.items.contains { $0.kind == .disk && $0.path == "/" && ($0.disk?.total ?? 0) > 0 })
        check("시작 화면: 파일 작업은 쓸 수 없음 (새 폴더·붙여넣기)", !p.canChangeFiles && !w.validateMenuItem(NSMenuItem(title: "", action: #selector(MainWindowController.newFolder(_:)), keyEquivalent: "")))
        let pinsBefore = w.store.list[w.store.current].pins.count
        check("시작 화면: 고정하기 ⌃⌘T·즐겨찾기에 추가는 쓸 수 없음 (::start를 폴더로 넣지 않는다)",
              !w.validateMenuItem(NSMenuItem(title: "", action: #selector(MainWindowController.togglePin(_:)), keyEquivalent: ""))
              && !w.validateMenuItem(NSMenuItem(title: "", action: #selector(MainWindowController.addFavorite(_:)), keyEquivalent: "")))
        w.togglePin(nil)
        w.addFavorite(nil)
        check("시작 화면: 그래도 불리면 아무것도 넣지 않음", w.store.list[w.store.current].pins.count == pinsBefore && !w.store.isPinned(PaneTab.startPath)
              && !((try? String(contentsOfFile: SelfTest.configFolder + "/favorites.txt", encoding: .utf8)) ?? "").contains(PaneTab.startPath))
        check("시작 화면: 감시할 폴더에 넣지 않음, 최근 위치에 적지 않음", !w.store.recent.contains(PaneTab.startPath))

        // 최근 위치: 다녀간 폴더가 보이고, 메뉴로 뺄 수 있다
        p.go(demo)
        await settle()
        p.goBack()
        await wait(0.2)
        check("시작 화면: 뒤로 가면 다시 시작 화면", p.tab.isStart)
        let recentRow = sv.items.firstIndex { $0.kind == .recent && $0.path == demo }
        check("시작 화면: 다녀간 폴더가 최근 위치 줄에 보임", recentRow != nil)
        if let r = recentRow {
            check("시작 화면: 최근 위치의 우클릭 메뉴 (열기·새 탭에서 열기 | 최근 위치에서 빼기)", titles(sv.menu(for: r)) == ["열기", "새 탭에서 열기", "-", "최근 위치에서 빼기"])
            run(sv.menu(for: r), "최근 위치에서 빼기")
            check("시작 화면: 최근 위치에서 빼면 기록과 화면에서 없어짐", !w.store.recent.contains(demo) && !sv.items.contains { $0.path == demo })
        }
        if let place = sv.items.firstIndex(where: { $0.kind == .place }) {
            check("시작 화면: 고정한 폴더 카드의 메뉴에는 빼기가 없음", titles(sv.menu(for: place)) == ["열기", "새 탭에서 열기"])
        }
        w.store.setSide(.startRecent, false)
        p.go(demo)
        await settle()
        p.goBack()
        await wait(0.2)
        check("시작 화면: 설정에서 최근 위치를 끄면 보이지 않고 적지 않음", !sv.items.contains { $0.kind == .recent } && !w.store.recent.contains(demo))
        w.store.setSide(.startRecent, true)
        p.refreshStart()

        // 키: 처음 누른 ↓는 테두리만, 다음부터 옮긴다. Return으로 이 탭에서 연다
        p.focus()
        sv.debugKey("home")
        check("시작 화면: 처음 누른 키는 테두리만 (자리는 그대로)", sv.debugState.cursor == 0 && sv.debugState.keys)
        sv.debugKey("right")
        check("시작 화면: →로 옆 카드", sv.debugState.cursor == 1)
        sv.debugKey("end")
        check("시작 화면: End로 마지막 (위치 칸)", sv.debugState.cursor == sv.items.count - 1 && sv.items.last?.kind == .disk)
        sv.debugKey("home")
        let first = sv.items.first?.path
        let tabsNow = p.tabs.count
        sv.debugKey("return")
        await settle()
        check("시작 화면: Return은 이 탭을 그 곳으로 채움 (탭이 늘지 않음, 뒤로 가면 시작 화면)", p.tab.path == first && p.tabs.count == tabsNow && p.tab.back.last == PaneTab.startPath)
        p.goBack()
        await wait(0.2)

        // 거르기: 글자를 치면 이름에 그 글자가 든 곳만 남고 맞는 첫 것에 테두리. Return은 그것을 연다
        w.filterHere(nil)
        p.debugTypeFilter("응용")
        check("시작 화면: 거르기는 이름으로 (응용 프로그램), 칩 안의 개수", !sv.items.isEmpty && sv.items.allSatisfy { $0.name.contains("응용") }
              && sv.debugState.cursor == 0 && sv.debugState.keys && p.debugTabStrip.filterCount == "\(sv.items.count)개")
        p.debugTypeFilter("없는 이름 ㅁㄴㅇ")
        check("시작 화면: 맞는 곳이 없으면 안내", sv.items.isEmpty)
        p.debugTypeFilter("응용")
        _ = p.debugFilterKey(#selector(NSResponder.insertNewline(_:)))
        await settle()
        check("시작 화면: 거르기 칸의 Return으로 맞는 첫 곳을 엶", p.tab.path == "/Applications" && !p.tab.isStart)
        p.goBack()
        await wait(0.2)
        check("시작 화면: 다른 곳에 갔다 오면 거른 글자는 풀림", p.tab.isStart && p.tab.filter.isEmpty && sv.items.count > 1)

        // ⌘+누르기·⌘Return·메뉴의 새 탭에서 열기: 시작 화면은 남고 새 탭에서
        let n = p.tabs.count
        sv.open(0, newTab: true)
        await settle()
        check("시작 화면: 새 탭에서 열기 (시작 화면 탭은 남음)", p.tabs.count == n + 1 && p.tab.path == first && p.tabs[p.current - 1].isStart)
        p.closeTab()
        await wait(0.2)
        sv.onOpen?(demo + "/없는 폴더", false)
        check("시작 화면: 없어진 곳은 열지 않고 알림", p.tab.isStart && p.toast.text.contains("찾을 수 없어요"))

        // 모두 닫기: 시작 화면 탭 하나만 남는다. 그 탭 하나면 모두 닫기가 없다. 닫은 탭은 다시 연다
        p.newTab(path: "/Library")
        await settle()
        run(p.tabMenu(0), "모두 닫기")
        await wait(0.2)
        check("시작 화면: 탭 메뉴의 모두 닫기는 시작 화면 탭 하나를 남김", p.tabs.count == 1 && p.tab.isStart)
        check("시작 화면: 시작 화면 탭 하나면 모두 닫기·경로 복사·고정이 없음", !titles(p.tabMenu(0)).contains("모두 닫기")
              && !titles(p.tabMenu(0)).contains("경로 복사") && !titles(p.tabMenu(0)).contains("이 공간에 고정"))
        check("시작 화면: 세션에 ::start로 적고 다시 열면 시작 화면 (Windows와 같은 말)", p.screen.tabs == [PaneTab.startPath]
              && PanesController.usable([PaneTab.startPath, "/없는/폴더"], active: 0).paths == [PaneTab.startPath])

        // 사이드바에서 고르면 빈 시작 화면 탭을 채운다 (새 탭에서 열기 설정이어도. Windows와 같다)
        w.sidebar.debugClick(path: "/Applications")
        await settle()
        check("시작 화면: 사이드바에서 고르면 그 탭을 채움 (새 탭을 더 열지 않음)", p.tabs.count == 1 && p.tab.path == "/Applications")

        // 처음처럼
        p.go(orig)
        await settle()
        p.toast.hide()
    }

    /// 작업 막대 (Windows와 같다): 오른쪽 끝부터 찾기, 새 폴더·숨김 항목, 칸 나누기. 신호등은 막대 높이의 가운데, 누르면 막대가 받는다
    static func workbarChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let bar = w.panes.workbar, p = w.panes.active
        bar.layoutSubtreeIfNeeded()
        let g = bar.debugGeom
        let right = bar.bounds.width - Tok.margin
        check("작업 막대: 높이 52, 칸 카드들 바로 위", bar.frame.minY == 0 && bar.frame.height == Tok.bar && w.panes.area.minY == Tok.bar)
        check("작업 막대: 오른쪽 끝부터 찾기·새 폴더와 숨김 항목·칸 나누기 (사이 8)",
              abs(g.search.maxX - right) < 0.5 && g.search.width == Tok.toolW
              && abs(g.tools.maxX - (g.search.minX - 8)) < 0.5 && g.newFolder.width == Tok.toolW && g.hidden.width == Tok.toolW
              && abs(g.layout.maxX - (g.tools.minX - 8)) < 0.5 && g.layout.width == 52
              && [g.search, g.tools, g.layout].allSatisfy { $0.minY == (Tok.bar - Tok.ctrl) / 2 && $0.height == Tok.ctrl })
        check("작업 막대: 단추가 그 자리에", bar.layoutButton.frame == g.layout && bar.newFolderButton.frame == g.newFolder
              && bar.hiddenButton.frame == g.hidden && w.search.box.frame == g.search)
        check("작업 막대: 이름표 (이름 + 단축키)",
              (bar.layoutButton.tipName, bar.layoutButton.tipKey) == ("화면 나누기", "⌥⌘1~5")
              && (bar.newFolderButton.tipName, bar.newFolderButton.tipKey) == ("새 폴더", "⇧⌘N")
              && (bar.hiddenButton.tipName, bar.hiddenButton.tipKey) == ("숨김 파일 보기", "⇧⌘."))
        check("작업 막대: 화면 나누기 메뉴 5개", w.debugLayoutMenu == PaneLayout.allCases.map(\.name))
        check("작업 막대: 새 폴더 단추는 메뉴의 새 폴더와 같이 켜짐", bar.newFolderButton.isEnabled == (p.canChangeFiles || p.inArchive))
        check("작업 막대: 숨김 항목 단추가 설정을 따름", bar.hiddenButton.isOn == w.showHidden)
        check("작업 막대: 시스템 도구 막대에 단추가 없고 고칠 수 없음",
              w.window?.toolbar?.items.isEmpty == true && w.window?.toolbar?.allowsUserCustomization == false)
        // 신호등: 막대(52)의 가운데 (맥의 비워 둔 도구 막대가 둔다)
        if let win = w.window, let close = win.standardWindowButton(.closeButton) {
            let r = close.convert(close.bounds, to: nil)
            let mid = win.frame.height - r.midY
            check("작업 막대: 신호등 단추가 막대 높이의 가운데", abs(mid - Tok.bar / 2) < 1.5)
            // 누르면 막대의 단추가 받는다 (시스템 도구 막대가 가로채지 않는다)
            let theme = win.contentView?.superview
            func hits(_ v: NSView) -> Bool {
                guard let theme else { return false }
                let c = v.convert(NSPoint(x: v.bounds.midX, y: v.bounds.midY), to: nil)
                return ((win as? MainWindow)?.coveredTarget(at: c) ?? theme.hitTest(theme.convert(c, from: nil))).map { $0 === v || $0.isDescendant(of: v) } ?? false
            }
            let searchButton = w.search.box.subviews.first { $0 is IconButton && !$0.isHidden }
            check("작업 막대: 누르면 막대의 단추가 받음", hits(bar.layoutButton) && hits(bar.newFolderButton) && hits(bar.hiddenButton) && searchButton.map(hits) == true)
            // 진짜 누르기처럼 창에 마우스 사건을 넘긴다: 창이 단추까지 보내야 숨김 파일 보기가 바뀐다
            func click(_ v: NSView) {
                let c = v.convert(NSPoint(x: v.bounds.midX, y: v.bounds.midY), to: nil)
                func mouse(_ type: NSEvent.EventType) -> NSEvent? {
                    NSEvent.mouseEvent(with: type, location: c, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                       windowNumber: win.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
                }
                guard let down = mouse(.leftMouseDown), let up = mouse(.leftMouseUp) else { return }
                NSApp.postEvent(up, atStart: false)
                win.sendEvent(down)
            }
            let hidden = w.showHidden
            click(bar.hiddenButton)
            let turned = w.showHidden != hidden
            click(bar.hiddenButton)
            check("작업 막대: 숨김 파일 단추를 마우스로 누르면 바뀌고, 다시 누르면 돌아옴", turned && w.showHidden == hidden)
        } else {
            check("작업 막대: 신호등 단추가 막대 높이의 가운데", false)
        }
        check("작업 막대: 손쉬운 사용 (막대와 단추 넷)", bar.accessibilityRole() == .toolbar && (bar.accessibilityChildren()?.count ?? 0) == 4)
    }

    /// 새 버전 알림: 작업 막대의 칩(자리·글자·누르기·내일 다시), 설정 스위치, 받은 파일 검사. 인터넷에는 묻지 않는다
    /// (묻고 받아 바꿔 넣는 것까지는 scripts/mac-test-update.sh)
    static func updateChecks(_ w: MainWindowController, check: (String, Bool) -> Void) {
        let bar = w.panes.workbar, chip = bar.updateChip, up = Updater.shared
        let tag = "https://github.com/noddish/sakadu/releases/tag/v"
        check("새 버전: 알릴 것이 없으면 칩이 없음", chip.isHidden && up.stage == nil && up.check)
        check("새 버전: 지금 버전은 새 버전이 아님", UpdateVersion(newerIn: tag + Core.version) == nil && UpdateVersion(newerIn: "https://github.com/login") == nil)
        guard let v = UpdateVersion(newerIn: tag + "99.0.0") else { return check("새 버전: 주소에서 버전을 읽음", false) }
        let offer = UpdateWork.Offer(version: v, sum: "")
        func shown(_ s: UpdateStage) -> Bool { !chip.isHidden && [s.text, s.short].contains(chip.press.label.text) && chip.press.accessibilityLabel() == s.text }

        up.debugShow(.ready(v), offer: offer)
        let g = bar.debugGeom
        check("새 버전: 칩이 칸 나누기 단추 바로 왼쪽에 (사이 8)", shown(.ready(v)) && abs(chip.frame.maxX - (g.layout.minX - 8)) < 0.5
              && chip.frame.minY == g.layout.minY && chip.frame.height == g.layout.height)
        check("새 버전: 칩의 글자와 ×가 겹치지 않음", !chip.close.isHidden && chip.press.frame.maxX <= chip.close.frame.minX && chip.close.frame.maxX <= chip.bounds.width + 0.5)
        check("새 버전: 손쉬운 사용 (칩의 두 단추가 더해짐)", (bar.accessibilityChildren()?.count ?? 0) == 6 && chip.press.accessibilityRole() == .button)
        if let win = w.window as? MainWindow, let theme = win.contentView?.superview {
            func hit(_ v: NSView) -> Bool {
                let c = v.convert(NSPoint(x: v.bounds.midX, y: v.bounds.midY), to: nil)
                return (win.coveredTarget(at: c) ?? theme.hitTest(theme.convert(c, from: nil))) === v
            }
            check("새 버전: 누르면 칩이 받음", hit(chip.press) && hit(chip.close))
        }
        up.debugShow(.getting(42), offer: offer)
        _ = bar.debugGeom
        check("새 버전: 받는 동안은 누르거나 닫을 수 없음", shown(.getting(42)) && chip.close.isHidden && !chip.press.accessibilityPerformPress())
        up.debugShow(.failed, offer: offer)
        _ = bar.debugGeom
        check("새 버전: 하지 못하면 직접 받기", shown(.failed) && !chip.close.isHidden)

        up.debugShow(.ready(v), offer: offer)
        Extracting.running += 1
        up.press()
        check("새 버전: 압축 파일에서 꺼내는 동안에는 바꾸지 않고 기다리게 함", up.stage == .ready(v) && up.note == UpdateTrouble.busy.text)
        Extracting.finished()
        w.panes.active.toast.hide()

        check("새 버전: ×를 누르면 하루 동안 알리지 않음 (설정에는 남음)", v.mayTell && chip.close.accessibilityPerformPress() && up.stage == nil && !v.mayTell && up.offer == offer)
        _ = bar.debugGeom
        check("새 버전: 닫으면 칩이 사라짐", chip.isHidden && (bar.accessibilityChildren()?.count ?? 0) == 4)
        up.setCheck(false)
        check("새 버전: 설정에서 끄면 저장하고 알리지 않음", !up.check && !UpdateRule.check && !v.mayTell && up.offer == nil)
        up.debugAnswer(.found(offer), byHand: false)
        check("새 버전: 꺼 두면 묻던 답이 와도 알리지 않음", up.offer == nil && up.stage == nil)
        up.debugAnswer(.latest, byHand: true)
        let app = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
        check("새 버전: 꺼 두고 '지금 확인' → 최신이라고 알림 (이 앱의 번호로)", up.byHand == .latest && up.byHand.text.contains("(\(app))") && up.offer == nil)
        up.lookNow()
        check("새 버전: 확인하지 못하면 그렇다고 알림 (자체 시험은 묻지 않는다)", up.byHand == .unknown && up.byHand.text != UpdateByHand.latest.text)
        up.debugAnswer(.found(offer), byHand: true)
        check("새 버전: 꺼 두고 '지금 확인' → 설정에서 업데이트할 수 있고 칩은 뜨지 않음", up.offer == offer && up.byHand == .idle && up.stage == nil && chip.isHidden)
        up.debugAnswer(.latest, byHand: true)
        up.forgetByHand()
        check("새 버전: 설정을 다시 열면 예전 결과를 잊음", up.byHand == .idle)
        up.debugShow(nil)
        up.setCheck(true)
        check("새 버전: 다시 켜면 알림", up.check && UpdateRule.check && v.mayTell)

        let file = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("sakadu-sum-\(getpid())")
        defer { try? FileManager.default.removeItem(at: file) }
        try? Data("abc".utf8).write(to: file)
        check("새 버전: 받은 파일의 검사값", UpdateWork.sha256(file) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        check("새 버전: 이 맥에서 열 수 있는 앱인지", UpdateWork.runs(on: "14.0") && UpdateWork.runs(on: "") && !UpdateWork.runs(on: "99.0"))
    }

    /// 걸러 보기 (이 폴더에서 거르기 ⇧⌘F): 경로 막대 자리의 입력 칸, 이름에 든 글자로 거르기, Esc로 풀기, 폴더를 옮기면 풀림
    static func filterChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("filter")
        defer {
            try? FileManager.default.removeItem(atPath: demo)
            try? FileManager.default.removeItem(atPath: (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-fake-trash-\(getpid())"))
        }
        let work = demo + "/업무".decomposedStringWithCanonicalMapping
        for name in ["Report-1.TXT", "report-2.txt", "메모.md"] { FileManager.default.createFile(atPath: work + "/" + name, contents: Data("x".utf8)) }
        let p = w.panes.active
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        func selected() -> [String] { p.selectedItems.map { $0.name.precomposedStringWithCanonicalMapping } }
        func settle(_ ok: () -> Bool = { true }) async -> Bool {
            for _ in 0..<30 {
                if FileDesk.shared.busy == 0 && !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        p.go(work)
        _ = await settle { names().count == 5 }
        let all = names()

        let item = NSApp.mainMenu?.items.first { $0.title == "편집" }?.submenu?.items.first { $0.action == #selector(MainWindowController.filterHere(_:)) }
        check("메뉴: 이 폴더에서 거르기 ⇧⌘F", item?.keyEquivalent == "f" && item?.keyEquivalentModifierMask == [.command, .shift])
        let strip = p.debugTabStrip
        check("거르기: 평소에는 거르기 칩이 없고 칩 줄 오른쪽에 돋보기", !p.debugFilter.shown && !strip.filtering && !strip.findButton.isHidden
              && strip.findButton.frame.maxX <= strip.bounds.maxX - Tok.spS && strip.findButton.frame.width == Tok.findW)
        w.filterHere(nil)
        await wait(0.1)
        check("거르기: ⇧⌘F로 칩 줄 오른쪽에 거르기 칩이 열리고 키보드를 받음 (돋보기는 숨음)", p.debugFilter.shown && p.debugFilter.typing && p.debugFilter.text.isEmpty
              && strip.filterField.placeholderString == nil && strip.findButton.isHidden && names() == all)
        check("거르기: 거르기 칩 안의 입력 칸이 탭 칩과 겹치지 않음",
              strip.items.indices.allSatisfy { strip.slotRect($0).maxX <= strip.filterField.frame.minX } && strip.filterField.frame.width > 40)
        p.debugTypeFilter("REPORT")
        check("거르기: 이름에 든 글자로 (대소문자를 가리지 않음), 맞는 첫 항목을 고름", names() == ["Report-1.TXT", "report-2.txt"] && selected() == ["Report-1.TXT"])
        p.select(rows: [])
        check("거르기: 몇 개 가운데 몇 개인지 (아래쪽 줄), 칩 안에는 남은 개수", p.debugStatus == "5개 중 2개" && strip.filterCount == "2개")
        p.select(rows: [0])
        check("거르기: 고르면 칩 안의 개수가 고른/남은 개수", strip.filterCount == "1/2개")
        p.select(rows: [])
        p.debugTypeFilter("견적")
        check("거르기: 디스크에 풀려 적힌 한글 이름도 맞음", names() == ["견적서 2026.pdf"])
        p.debugTypeFilter("없는 이름")
        check("거르기: 맞는 것이 없으면 그렇다고 알림", names().isEmpty && p.debugMessage == "‘없는 이름’에 맞는 것이 없어요")
        p.debugTypeFilter("report")
        // Return은 고른 것을 연다 (Windows와 같다. 전에는 거른 채로 목록으로 갔다: 2026-12-17에 Windows를 따르게 바꿨다)
        var opened: [URL] = []
        let keepOpen = PaneViewController.openFiles
        PaneViewController.openFiles = { opened += $0 }
        let returned = p.debugFilterKey(#selector(NSResponder.insertNewline(_:)))
        for _ in 0..<30 where opened.isEmpty { await wait(0.1) }
        PaneViewController.openFiles = keepOpen
        check("거르기: Return은 고른 것(맞는 첫 항목)을 열고 거른 채 그대로", returned && opened.map(\.lastPathComponent) == ["Report-1.TXT"] && p.debugFilter.shown
              && p.debugFilter.text == "report" && names().count == 2 && p.debugMessage == nil)

        // 거른 채로: 정렬을 바꿔도, 폴더가 바뀌어 다시 읽어도 그대로
        p.setSort(desc: true)
        check("거르기: 정렬을 바꿔도 거른 채", names() == ["report-2.txt", "Report-1.TXT"])
        p.setSort(desc: false)
        FileManager.default.createFile(atPath: work + "/report-3.txt", contents: nil)
        FileManager.default.createFile(atPath: work + "/다른 것.txt", contents: nil)
        let reread = await settle { names().count == 3 }
        check("거르기: 폴더가 바뀌어 다시 읽어도 거른 채 (맞는 것만 더 보임)", reread && names() == ["Report-1.TXT", "report-2.txt", "report-3.txt"] && p.tab.listing?.total == 7)

        // 탭마다 따로: 새 탭에는 없고, 돌아오면 그대로
        p.newTab()
        _ = await settle()
        check("거르기: 탭마다 따로 (새 탭은 거르지 않음)", !p.debugFilter.shown && names().count == 7)
        p.closeTab()
        _ = await settle()
        check("거르기: 탭으로 돌아오면 거른 채 그대로", p.debugFilter.shown && p.debugFilter.text == "report" && names().count == 3)

        // 새 폴더: 걸러 보기에 걸려 안 보일 테니 먼저 풀고 이름 칸을 연다
        w.newFolder(nil)
        let made = await settle { p.renaming != nil }
        check("거르기: 새 폴더를 만들면 풀고 이름 칸을 엶", made && p.tab.filter.isEmpty && !p.debugFilter.shown && names().contains("새 폴더"))
        p.renaming?.end(nil)
        p.undo(nil)
        _ = await settle { !names().contains("새 폴더") }

        // Esc: 목록에서도, 입력 칸에서도 풀린다
        w.filterHere(nil)
        p.debugTypeFilter("메모")
        p.focus()
        check("거르기: 걸러 둔 채 목록에 있음", names() == ["메모.md"] && p.debugFilter.shown && !p.debugFilter.typing)
        w.cancelOperation(nil)
        check("거르기: 목록에서 Esc로 풀림 (경로가 다시 보임)", p.tab.filter.isEmpty && !p.debugFilter.shown && names().count == 7)
        w.filterHere(nil)
        p.debugTypeFilter("메모")
        check("거르기: 입력 칸에서 Esc로 풀고 목록으로", p.debugFilterKey(#selector(NSResponder.cancelOperation(_:))) && p.tab.filter.isEmpty && !p.debugFilter.shown
              && !p.debugFilter.typing && names().count == 7)
        w.filterHere(nil)
        await wait(0.1)
        p.focus()
        await wait(0.1)
        check("거르기: 아무것도 치지 않고 떠나면 입력 칸이 닫힘", !p.debugFilter.shown && !strip.findButton.isHidden)
        strip.findButton.performClick(nil)
        await wait(0.1)
        check("거르기: 돋보기를 누르면 거르기 칩이 열리고 키보드를 받음", p.debugFilter.shown && p.debugFilter.typing)
        p.focus()
        await wait(0.1)

        // 목록에서 글자를 치면 바로 거르기 (Windows와 같다. 이름으로 건너뛰지 않는다)
        let key = { (c: String, m: NSEvent.ModifierFlags) in
            NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: m, timestamp: 0, windowNumber: 0, context: nil,
                             characters: c, charactersIgnoringModifiers: c, isARepeat: false, keyCode: 0)!
        }
        let down = String(utf16CodeUnits: [unichar(NSDownArrowFunctionKey)], count: 1)
        check("글자 거르기: 글자·숫자·⇧ 글자는 거르기를 열고, ⌘·⌃·⌥·빈칸·방향 키·Return은 열지 않음",
              PaneViewController.typesText(key("r", [])) && PaneViewController.typesText(key("2", [])) && PaneViewController.typesText(key("R", .shift))
              && ![key("r", .command), key("r", .control), key("r", .option), key(" ", []), key(down, [.function, .numericPad]), key("\r", [])]
                .contains { PaneViewController.typesText($0) })
        p.debugListKey("2", keyCode: 19)
        await wait(0.1)
        let typed = names()
        check("글자 거르기: 목록에서 글자를 치면 거르기 칩이 열리고 그 글자로 거름 (맞는 첫 항목을 고름)",
              p.debugFilter.shown && p.debugFilter.typing && p.debugFilter.text == "2" && typed.count >= 2 && typed.contains("report-2.txt")
              && typed.allSatisfy { $0.contains("2") } && selected() == [typed[0]])
        _ = p.debugFilterKey(#selector(NSResponder.moveDown(_:)))
        let movedDown = typed.count >= 2 && selected() == [typed[1]]
        _ = p.debugFilterKey(#selector(NSResponder.moveUp(_:)))
        check("글자 거르기: 입력 칸에서 ↓·↑로 목록에서 고른 것을 옮김 (키보드는 입력 칸에 그대로)", movedDown && selected() == [typed[0]] && p.debugFilter.typing)
        p.debugFilterBackspace()
        await wait(0.1)
        check("글자 거르기: 목록에서 쳐서 연 칩은 글자를 다 지우면 닫히고 목록으로", !p.debugFilter.shown && !p.debugFilter.typing && p.tab.filter.isEmpty
              && names().count == 7 && p.view.window?.firstResponder === p.debugListView)
        w.filterHere(nil)
        await wait(0.1)
        p.debugFilterInsert("2")
        p.debugFilterBackspace()
        await wait(0.1)
        check("글자 거르기: ⇧⌘F로 연 칩은 글자를 다 지워도 남음", p.debugFilter.shown && p.debugFilter.typing && p.tab.filter.isEmpty)
        p.focus()
        await wait(0.1)
        p.setStop(.iconM)
        _ = await settle()
        p.focus()
        await wait(0.1)
        p.debugListKey("2", keyCode: 19)
        await wait(0.1)
        check("글자 거르기: 아이콘 보기에서도 글자를 치면 거름", p.debugFilter.shown && p.debugFilter.text == "2" && !names().isEmpty && names().allSatisfy { $0.contains("2") })
        _ = p.debugFilterKey(#selector(NSResponder.cancelOperation(_:)))
        p.setStop(.list)
        _ = await settle()

        // 다른 폴더로 가면 풀린다 (돌아와도 거르지 않는다)
        w.filterHere(nil)
        p.debugTypeFilter("report")
        p.goUp()
        _ = await settle { p.tab.path == demo }
        check("거르기: 다른 폴더로 가면 풀림", p.tab.filter.isEmpty && !p.debugFilter.shown && names().count == 3)
        p.goBack()
        _ = await settle { p.tab.path == work }
        check("거르기: 돌아와도 거르지 않음", !p.debugFilter.shown && names().count == 7)

        p.go(NSHomeDirectory())
        _ = await settle()
    }

    /// 바깥에서 넘어온 경로 (Dock 아이콘에 놓기, Finder의 다음으로 열기, `open -a`): 맥이 앱에 넘기는 것과 같은 길(앱 위임자)로 보낸다
    static func externalOpenChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let fm = FileManager.default
        let demo = makeDemoFolder("external")
        defer { try? fm.removeItem(atPath: demo) }
        let docs = demo + "/" + "문서".decomposedStringWithCanonicalMapping
        let work = demo + "/" + "업무".decomposedStringWithCanonicalMapping
        try? fm.createDirectory(atPath: demo + "/도구.app", withIntermediateDirectories: true)
        let p = w.panes.active
        p.go(NSHomeDirectory())
        await wait(0.3)
        let start = p.tabs.count, home = p.tab.path
        func selected() -> [String] { p.selectedItems.map { $0.name.precomposedStringWithCanonicalMapping } }
        func settle(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<30 {
                if !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        func send(_ paths: [String]) { (NSApp.delegate as? AppDelegate)?.application(NSApp, open: paths.map { URL(fileURLWithPath: $0) }) }

        let types = Bundle.main.infoDictionary?["CFBundleDocumentTypes"] as? [[String: Any]] ?? []
        check("바깥에서 열기: 폴더를 열 수 있다고 맥에 알림 (기본 앱은 Finder 그대로)", types.contains {
            ($0["LSItemContentTypes"] as? [String]) == ["public.folder"] && $0["LSHandlerRank"] as? String == "Alternate" && $0["CFBundleTypeRole"] as? String == "Viewer"
        })

        send([docs])
        check("바깥에서 열기: 폴더는 지금 칸의 새 탭으로", await settle { p.tab.path == docs } && p.tabs.count == start + 1 && p.tabs[p.current - 1].path == home)
        send([docs + "/" + "회의록.md".decomposedStringWithCanonicalMapping])
        check("바깥에서 열기: 파일은 그 폴더를 새 탭으로 열고 고름", await settle { selected() == ["회의록.md"] } && p.tab.path == docs && p.tabs.count == start + 2)
        send([docs + "/" + "회의록.md".decomposedStringWithCanonicalMapping, docs + "/" + "2026 주간보고.xlsx".decomposedStringWithCanonicalMapping])
        check("바깥에서 열기: 한 폴더의 파일이 여럿이면 탭 하나에 첫 파일", await settle { p.tabs.count == start + 3 && selected() == ["회의록.md"] } && p.tab.path == docs)
        send([demo + "/도구.app"])
        check("바깥에서 열기: 앱 같은 패키지는 파일처럼 (그 폴더에서 고름)", await settle { p.tab.path == demo && selected() == ["도구.app"] } && p.tabs.count == start + 4)
        send([docs, work])
        check("바깥에서 열기: 폴더가 여럿이면 하나씩 새 탭, 마지막 것이 지금 탭", await settle { p.tab.path == work } && p.tabs.count == start + 6 && p.tabs[p.current - 1].path == docs)
        send([demo + "/" + "없는 폴더".decomposedStringWithCanonicalMapping])
        await wait(0.2)
        check("바깥에서 열기: 없는 경로는 열지 않고 알림", p.tabs.count == start + 6 && p.tab.path == work && !p.toast.isHidden && p.toast.text.contains("찾을 수 없어요"))
        send([docs + "/../" + "업무".decomposedStringWithCanonicalMapping + "/"])
        check("바깥에서 열기: ..와 끝의 /는 정리", await settle { p.tabs.count == start + 7 } && p.tab.path == work)

        w.showCommands(nil)
        let wasOpen = w.commands.isOpen
        send([docs])
        let opened = await settle { p.tab.path == docs }
        check("바깥에서 열기: 명령 메뉴가 덮고 있으면 닫고 연다", wasOpen && !w.commands.isOpen && opened)

        // 창이 생기기 전(꺼진 앱을 경로로 켤 때)에 오면 모아 두었다가 창을 만든 뒤에 연다
        let fresh = AppDelegate()
        let before = p.tabs.count
        fresh.application(NSApp, open: [URL(fileURLWithPath: docs), URL(string: "https://example.com")!])
        check("바깥에서 열기: 창이 생기기 전이면 모아 둠 (파일 주소만)", fresh.pendingOpen == [docs] && p.tabs.count == before)

        while p.tabs.count > start { p.closeTab() }
        p.go(home)
        _ = await settle { p.tab.path == home }
    }

    /// 사이드바 짜임 (Windows side_slots와 같다): 두 묶음 사이 구분선, 짧으면 아래 묶음을 바닥에 붙이기, 줄 자리, 지금 위치 카드와 올림 바탕,
    /// 늘 보일 곳, Pinned 묶음에 끌어 놓아 고정하기
    static func sidebarLayoutChecks(_ w: MainWindowController, check: (String, Bool) -> Void) async {
        let side = w.sidebar, home = NSHomeDirectory()
        // 지금 폴더(홈)를 따라 펼친 이 Mac의 트리는 접어 두고 본다 (위 묶음이 짧아야 바닥 붙이기를 볼 수 있다)
        side.setComputerOpen(false)
        check("사이드바 짜임: 구분선 줄은 SIDE_DIVIDER_H(17)에 바닥 붙이기만큼 더함", Tok.sideDividerH == 17 && abs(side.debugDividerHeight - (Tok.sideDividerH + side.debugLowerExtra)) < 0.5)
        check("사이드바 짜임: 위 묶음이 짧으면 아래 묶음은 목록 아래 끝에 붙음 (마지막 줄 아래 4)", side.debugLowerExtra > 0 && abs(side.debugBottomGap - 4) <= 1)
        // 줄 자리: 줄은 양옆 8 안, 아이콘 8, 이름 32. 그룹 안은 이름을 20 더, 트리 한 단은 아이콘을 20 더
        typealias Row = SidebarViewController.Row
        let plain = Row(title: "a", path: "/a", art: .folder)
        var grouped = plain
        grouped.inGroup = 0
        var tree = plain
        tree.depth = 1
        check("사이드바 짜임: 이름은 줄 왼쪽에서 32 (뷰에서 40), 아이콘은 8 (뷰에서 16)", SidebarRowView.labelX(plain) == 40 && SidebarRowView.iconX(plain, width: 252) == 16)
        check("사이드바 짜임: 그룹 안 줄은 이름을 20 들여 씀, 트리 한 단은 아이콘을 20 들여 씀",
              SidebarRowView.labelX(grouped) == 60 && SidebarRowView.iconX(grouped, width: 252) == 36 && SidebarRowView.iconX(tree, width: 252) == 36 && SidebarRowView.labelX(tree, width: 252) == 60)
        check("사이드바 짜임: 좁으면 트리 들여쓰기를 멈춰 이름 96을 남김", SidebarRowView.iconX({ var t = tree; t.depth = 9; return t }(), width: 200) == 8 + 8 + (200 - 16 - 8 - 16 - 8 - 96))
        check("사이드바: 지금 칸의 폴더 줄은 떠 있는 카드", side.debugIsCurrent(path: home) && !side.debugIsCurrent(path: "/Applications"))
        check("사이드바: 마우스를 올린 줄에 옅은 면", side.debugHover(path: "/Applications") && !side.debugHover(path: nil))
        // 늘 보일 곳 (세션의 places, Windows와 같은 이름): 이 Mac 다음 줄들
        // 지금 폴더를 따라 펼친 이 Mac의 트리 줄은 접어 두고 본다
        side.setComputerOpen(false)
        side.placeKeys = ["downloads", "nothing", "/"]
        side.debugRefill()
        let t = side.debugTitles
        let disk = SidebarViewController.disks().first { $0.path == "/" }?.title ?? "?"
        check("사이드바: 늘 보일 곳은 이 Mac 다음 (이름은 맥의 같은 폴더, 디스크 경로는 그 디스크. 모르는 이름은 뺌)",
              t.firstIndex(of: "이 Mac").map { Array(t[($0 + 1)...].prefix(2)) } == [Fmt.displayName(home + "/Downloads"), disk])
        side.placeKeys = w.store.places
        side.debugRefill()
        // Pinned 묶음에 끌어 놓으면 이 공간에 고정
        check("사이드바: 고정한 곳 묶음에 끌어 오면 고정할 수 있음 (빈 것은 아님)", side.debugDragOverPinned(["/Library"]) && !side.debugDragOverPinned([]))
        check("사이드바: 고정한 곳 묶음에 놓으면 고정됨", side.debugDropOnPinned(["/Library"]) && w.store.isPinned("/Library") && side.debugTitles.contains(Fmt.displayName("/Library")))
        check("사이드바: 이미 고정한 것을 다시 놓으면 그대로 두고 알림", !side.debugDropOnPinned(["/Library"]) && w.panes.active.toast.text == "이미 이 공간에 고정돼 있어요")
        side.onUnpin?("/Library")
        check("사이드바: 고정 시험 뒤 처음대로 (안내 줄)", !w.store.isPinned("/Library") && side.debugTitles.contains(SidebarViewController.pinHint.title))
    }

    /// 사이드바 줄 누르기 (Windows와 같은 규칙, 같은 설정): 그 폴더가 이미 열려 있으면 그 탭으로 가고,
    /// 아니면 새 탭에서 연다. ⌘를 누른 채면 반대로(지금 탭에서). 설정을 끄면 지금 탭에서 열고, 열린 탭으로 가지 않는다
    static func sidebarOpenChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let side = w.sidebar, home = NSHomeDirectory()
        let apps = "/Applications"
        func paths(_ p: PaneViewController) -> [String] { p.tabs.map(\.path) }
        let p = w.panes.active
        p.go(home)
        await wait(0.3)
        let start = paths(p)
        check("사이드바 설정의 기본값: 새 탭에서 열기 켬, 열린 탭으로 가기 켬", w.store.side(.newTab) && w.store.side(.reuseTab) && !w.store.side(.commonFirst))

        side.debugClick(path: apps)
        await wait(0.3)
        check("사이드바: 폴더를 누르면 새 탭에서 열림", paths(p) == start + [apps] && p.tab.path == apps)
        side.debugClick(path: home)
        await wait(0.2)
        check("사이드바: 이미 열린 폴더는 새로 열지 않고 그 탭으로", paths(p) == start + [apps] && p.tab.path == home)
        side.debugClick(path: apps, command: true)
        await wait(0.2)
        check("사이드바: 열린 탭으로 가기는 ⌘를 눌러도 먼저", paths(p) == start + [apps] && p.tab.path == apps)
        let computer = SidebarViewController.computerPath
        side.debugClick(path: computer, command: true)
        await wait(0.3)
        check("사이드바: ⌘를 누른 채면 반대로 (지금 탭에서)", paths(p) == start + [computer] && p.tab.path == computer)

        // 다른 칸에 열려 있으면 그 칸의 그 탭으로 간다
        let two = NSMenuItem()
        two.tag = PaneLayout.twoH.rawValue
        w.setLayout(two)
        await wait(0.4)
        let first = w.panes.activeIndex, other = w.panes.panes.indices.first { $0 != first } ?? 0
        w.panes.panes[other].go(apps)
        await wait(0.3)
        let otherTabs = paths(w.panes.panes[other])
        side.debugClick(path: apps)
        await wait(0.2)
        check("사이드바: 다른 칸에 열린 폴더면 그 칸으로", w.panes.activeIndex == other && paths(w.panes.panes[other]) == otherTabs && paths(w.panes.panes[first]) == start + [computer])

        // 칸을 하나로 줄이면 접힌 칸의 탭으로는 가지 않는다 (화면에 없는 칸이 지금 칸이 되면 안 된다)
        w.panes.panes[1].go(NSTemporaryDirectory())
        await wait(0.3)
        let hiddenPath = w.panes.panes[1].tab.path
        let oneItem = NSMenuItem()
        oneItem.tag = PaneLayout.one.rawValue
        w.setLayout(oneItem)
        await wait(0.4)
        check("사이드바: 접힌 칸에 열린 폴더는 열린 탭으로 치지 않음", !w.panes.showTab(at: hiddenPath) && w.panes.activeIndex == 0 && w.panes.panes.count > 1)
        w.setLayout(two)
        await wait(0.4)
        w.panes.panes[1].go(apps)
        w.panes.paneDidActivate(w.panes.panes[other])
        await wait(0.3)

        // 설정을 끄면: 지금 탭에서 열고, 같은 폴더도 새로 연다. ⌘를 누른 채면 새 탭
        w.setSide(.newTab, false)
        w.setSide(.reuseTab, false)
        let q = w.panes.active
        let before = paths(q)
        side.debugClick(path: home)
        await wait(0.3)
        check("사이드바: 설정을 끄면 지금 탭에서 열림 (다른 칸에 열려 있어도)", w.panes.activeIndex == other && paths(q) == before.dropLast() + [home])
        side.debugClick(path: home, command: true)
        await wait(0.3)
        check("사이드바: 끈 채로 ⌘를 누르면 새 탭에서", paths(q) == before.dropLast() + [home, home])
        q.closeTab()
        w.setSide(.newTab, true)
        w.setSide(.reuseTab, true)

        // 뒷정리: 칸 하나, 탭 하나, 홈으로
        let one = NSMenuItem()
        one.tag = PaneLayout.one.rawValue
        w.setLayout(one)
        await wait(0.4)
        let r = w.panes.active
        while r.tabs.count > 1 { r.closeTab() }
        r.go(home)
        await wait(0.3)
        check("사이드바 시험 뒤: 탭 하나, 홈", paths(r) == [home])

        // 설정 창: 켜고 끄면 바로 적용되고 세션 파일(임시 설정 폴더)에 적힌다
        guard let app = NSApp.delegate as? AppDelegate else { return }
        let none = SettingsModel(indexAtStartup: false, save: { _ in true }, onChange: { _ in },
                                 places: SearchPlaces(icloud: { false }, setICloud: { _ in true }, folders: { [] }, add: { _ in true }, remove: { _ in true }, pick: { [] }),
                                 onPlaces: {})
        let model = SettingsModel(indexAtStartup: false, save: { _ in true }, onChange: { _ in },
                                  places: SearchPlaces(icloud: { false }, setICloud: { _ in true }, folders: { [] }, add: { _ in true }, remove: { _ in true }, pick: { [] }),
                                  onPlaces: {}, side: w.sideDesk)
        app.settings.forget()
        app.settings.show { model }
        check("설정의 사이드바: 지금 값을 보임 (길이 없으면 구역도 없음)", model.sideNewTab && model.sideReuseTab && model.side != nil && none.side == nil)
        await wait(0.3)
        let settingsH = app.settings.debugWindow?.frame.height ?? 0
        check("설정 창: 화면의 쓸 수 있는 높이를 넘지 않음 (넘치면 안에서 스크롤)", settingsH > 100 && settingsH <= (NSScreen.main?.visibleFrame.height ?? 0))
        func sessionText() -> String { (try? String(contentsOfFile: configFolder + "/session.txt", encoding: .utf8)) ?? "" }
        let previousTab = model.newTabPlace, previousPreview = model.showPreview
        let previousFollow = model.treeFollow, previousRecent = model.startRecent
        model.newTabPlace = "::same"
        check("설정: 새 탭은 지금 폴더", w.newTabPlace() == nil && sessionText().contains("newtab2=::same\n"))
        model.newTabPlace = previousTab
        model.startRecent = false
        check("설정: 시작 화면 최근 위치 끄기", !w.store.side(.startRecent) && sessionText().contains("startrecent=0\n"))
        model.startRecent = previousRecent
        // 최근 위치 비우기 (Windows 설정 › 일반과 같다): 남은 수를 보이고, 비우면 기록·세션 파일에서 없어진다
        let keptRecent = w.store.recent
        w.store.noteRecent(home)
        model.refreshSide()
        check("설정: 남은 최근 위치 수를 보임", model.recentCount == w.store.recent.count && model.recentCount > 0)
        model.clearRecent()
        check("설정: 최근 위치 비우기", w.store.recent.isEmpty && model.recentCount == 0 && !sessionText().contains("recent=" + home))
        for path in keptRecent.reversed() { w.store.noteRecent(path) }
        w.saveNow()
        model.treeFollow = false
        check("설정: 폴더 따라가기 끄기", !side.treeFollow && sessionText().contains("treefollow=0\n"))
        let restored = MainWindowController(persists: false)
        check("설정: 따라가기를 끄고 창을 다시 열면 트리를 읽지 않음",
              restored.sidebar.currentPath == home && !restored.sidebar.treeFollow && restored.sidebar.treeReads == 0)
        restored.window?.close()
        model.treeFollow = previousFollow
        let hadMusic = model.hasPlace("music")
        model.setPlace("music", !hadMusic)
        check("설정: 늘 보일 곳 바꾸기", model.hasPlace("music") != hadMusic && model.placeKeys == w.store.places)
        model.setPlace("music", hadMusic)
        model.showPreview = !previousPreview
        check("설정: 지금 작업 공간 미리 보기 창", w.panes.previewOpen == !previousPreview)
        model.showPreview = previousPreview
        model.sideNewTab = false
        check("설정의 사이드바: 끄면 세션 파일에 적힘", !w.store.side(.newTab) && sessionText().contains("sidenewtab=0\nreusetab=1\n"))
        side.debugClick(path: apps)
        await wait(0.3)
        check("설정의 사이드바: 끄자마자 지금 탭에서 열림", paths(r) == [apps])
        model.sideReuseTab = false
        check("설정의 사이드바: 열린 탭으로 가기를 끔", !w.store.side(.reuseTab) && sessionText().contains("sidenewtab=0\nreusetab=0\n"))
        model.sideNewTab = true
        model.sideReuseTab = true
        check("설정의 사이드바: 다시 켜면 처음 값으로", w.store.side(.newTab) && w.store.side(.reuseTab) && sessionText().contains("sidenewtab=1\nreusetab=1\n"))
        // 화면: 테마와 날짜 꼴 (세션 파일의 theme=·dates=. Windows와 같은 값)
        let day = Date(timeIntervalSince1970: 1_793_664_720)  // 2026-11-03 무렵
        let fullText = { () -> String in let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd HH:mm"; return f.string(from: day) }()
        check("설정의 화면: 처음은 맥 설정을 따르고 오늘·어제 꼴", model.theme == 0 && model.dates == 0 && NSApp.appearance == nil && !Fmt.fullDates && Fmt.date(Date()).hasPrefix("오늘 "))
        model.theme = 2
        check("설정의 화면: 어둡게를 고르면 바로 걸리고 세션 파일에 적힘", NSApp.appearance?.name == .darkAqua && sessionText().contains("theme=dark\n")
              && w.window?.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua)
        model.theme = 1
        check("설정의 화면: 밝게", NSApp.appearance?.name == .aqua && sessionText().contains("theme=light\n"))
        model.dates = 1
        check("설정의 화면: 날짜를 숫자 꼴로 바꾸면 바로 걸리고 세션 파일에 적힘", Fmt.fullDates && sessionText().contains("dates=full\n") && Fmt.date(day) == fullText
              && Fmt.date(Date()).hasPrefix("20") && Fmt.shortDate(day) == String(fullText.prefix(10)))
        let lookAgain = MainWindowController(persists: false)
        check("설정의 화면: 다시 켜도 남음", lookAgain.store.look(.theme) == 1 && lookAgain.store.look(.dates) == 1)
        lookAgain.window?.close()
        model.theme = 0
        model.dates = 0
        check("설정의 화면: 처음 값으로 되돌림", NSApp.appearance == nil && !Fmt.fullDates && sessionText().contains("theme=system\n") && sessionText().contains("dates=relative\n"))
        // 화면: 글꼴 (세션 파일의 font=. Windows와 같은 자리. 기본은 맥 시스템 글꼴)
        let systemFamily = NSFont.systemFont(ofSize: 14).familyName
        let field = SingleLineField(frame: .zero)
        check("설정의 글꼴: 처음은 기본(시스템 글꼴)", model.font == "" && TypeStyle.family == nil && TypeStyle.body.font.familyName == systemFamily
              && sessionText().contains("font=\n") && SettingsModel.fontFamilies.contains("Apple SD Gothic Neo"))
        model.font = "Apple SD Gothic Neo"
        check("설정의 글꼴: 고르면 바로 걸리고 세션 파일에 적힘", TypeStyle.family == "Apple SD Gothic Neo" && sessionText().contains("font=Apple SD Gothic Neo\n")
              && TypeStyle.body.font.familyName == "Apple SD Gothic Neo" && TypeStyle.body.font.pointSize == TypeStyle.body.size)
        check("설정의 글꼴: 굵은 단계는 그 글꼴의 굵은 꼴, 날짜 열은 그 글꼴의 고정폭 숫자", TypeStyle.strong.font.familyName == "Apple SD Gothic Neo"
              && TypeStyle.strong.font.fontName != TypeStyle.body.font.fontName
              && TypeStyle.meta.font.familyName == "Apple SD Gothic Neo")
        check("설정의 글꼴: 오래 쓰는 입력 칸도 따라옴, 글 파일 미리 보기는 시스템 고정폭", field.font?.familyName == "Apple SD Gothic Neo"
              && TypeStyle.mono.font.familyName != "Apple SD Gothic Neo")
        let fontAgain = MainWindowController(persists: false)
        check("설정의 글꼴: 다시 켜도 남음", fontAgain.store.font == "Apple SD Gothic Neo")
        fontAgain.window?.close()
        _ = w.store.setFont("Sakadu Missing Font")
        w.applyFont()
        check("설정의 글꼴: 이 맥에 없는 글꼴(Windows에서 고른 것 따위)이면 시스템 글꼴로 그림", TypeStyle.family == nil && TypeStyle.body.font.familyName == systemFamily
              && field.font?.familyName == systemFamily)
        model.font = ""
        check("설정의 글꼴: 기본으로 되돌림", TypeStyle.family == nil && w.store.font == "" && sessionText().contains("font=\n"))

        // 구역 순서: 고정한 곳(이 공간의 것)과 즐겨찾기·위치 가운데 어느 쪽을 위에 둘지
        w.togglePin(nil)
        func heads(_ s: SidebarViewController = side) -> [String] { s.debugTitles.filter { $0.hasPrefix("#") } }
        check("사이드바 구역 순서: 처음에는 고정한 곳이 위", heads() == ["#pinned", "#places", "#favs"] && !model.sideCommonFirst)
        model.sideCommonFirst = true
        check("사이드바 구역 순서: 바꾸면 즐겨찾기(이 Mac 포함)가 위, 세션 파일에 적힘", heads() == ["#places", "#favs", "#pinned"] && sessionText().contains("sidefirst=common"))
        let again = MainWindowController(persists: false)
        check("사이드바 구역 순서: 다시 켜도 그대로", heads(again.sidebar) == ["#places", "#favs", "#pinned"])
        again.window?.close()
        side.debugClick(path: apps)
        await wait(0.3)
        check("사이드바 구역 순서: 바꾼 뒤에도 줄을 누르면 열림", r.tab.path == apps)
        model.sideCommonFirst = false
        check("사이드바 구역 순서: 되돌리면 고정한 곳이 위", heads() == ["#pinned", "#places", "#favs"] && sessionText().contains("sidefirst=pins"))
        w.togglePin(nil)
        check("사이드바 구역 순서 시험 뒤: 고정한 것 없음 (안내 줄)", side.debugTitles.contains(SidebarViewController.pinHint.title))
        app.settings.close()
        app.settings.forget()
        while r.tabs.count > 1 { r.closeTab() }
        r.go(home)
        await wait(0.3)
    }

    /// 맨 위에 고정: 폴더에 붙고(임시 설정 폴더의 folder-tops.txt), 어떤 정렬에서도 맨 위, 이름을 바꾸거나 되돌려도 따라간다.
    /// 같은 폴더를 연 다른 탭도 함께 바뀐다
    static func topChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("tops")
        defer {
            try? FileManager.default.removeItem(atPath: demo)
            try? FileManager.default.removeItem(atPath: (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-fake-trash-\(getpid())"))
        }
        let work = demo + "/업무".decomposedStringWithCanonicalMapping
        for name in ["a.txt", "b.txt"] { FileManager.default.createFile(atPath: work + "/" + name, contents: Data("x".utf8)) }
        let p = w.panes.active
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        func pick(_ name: String) { p.select(rows: names().firstIndex(of: name).map { [$0] } ?? []) }
        func settle(_ ok: () -> Bool = { true }) async -> Bool {
            for _ in 0..<30 {
                if FileDesk.shared.busy == 0 && !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        func fileText() -> String { (try? String(contentsOfFile: configFolder + "/folder-tops.txt", encoding: .utf8)) ?? "" }
        p.go(work)
        _ = await settle()
        let plain = names()
        check("맨 위에 고정: 처음에는 이름순, 표시 없음", plain == ["a.txt", "b.txt", "견적서 2026.pdf", "계약서 초안.pages"] && p.debugPinMarks.isEmpty && p.topState == nil)

        pick("b.txt")
        let rowMenu = p.contextMenu(row: p.selectedRows.first)?.items.map(\.title) ?? []
        let fileItem = NSApp.mainMenu?.items.first { $0.title == "파일" }?.submenu?.items.first { $0.action == #selector(MainWindowController.toggleTop(_:)) }
        check("맨 위에 고정: 우클릭 메뉴와 파일 메뉴에 있음", rowMenu.contains("맨 위에 고정") && fileItem.map { w.validateMenuItem($0) && $0.title == "맨 위에 고정" } == true)
        check("맨 위에 고정: 메뉴 막대에 ⌃⌘P", fileItem?.keyEquivalent == "p" && fileItem?.keyEquivalentModifierMask == [.control, .command])
        // 메뉴 막대 전체에서 같은 키·같은 보조 키를 가진 항목이 둘이면 한쪽은 눌리지 않는다
        var keys: [String: NSMenuItem] = [:], clash: [String] = []
        func walk(_ m: NSMenu) {
            for item in m.items {
                if let sub = item.submenu { walk(sub) }
                guard !item.keyEquivalent.isEmpty, !item.isAlternate else { continue }
                // 대문자 키는 ⇧를 뜻한다 ("T"와 ⇧+"t"는 같은 키)
                let upper = item.keyEquivalent != item.keyEquivalent.lowercased()
                let mods = item.keyEquivalentModifierMask.intersection([.command, .option, .control, .shift]).union(upper ? .shift : [])
                let k = item.keyEquivalent.lowercased() + "|\(mods.rawValue)"
                if let other = keys[k] {
                    // AppKit이 같은 받아쓰기 명령을 여러 메뉴에 넣기도 한다. 앱이 정한 키와 겹치면 여전히 실패한다.
                    // && 대신 쉼표로 잇는다: &&의 오른쪽은 클로저라 release 빌드(-O)의 동시성 검사가 MenuItem을 넘기는 것으로 보고 막는다
                    if other.action == Selector(("startDictation:")), other.action == item.action, other.title == item.title { continue }
                    clash.append("\(other.title) · \(item.title)")
                } else { keys[k] = item }
            }
        }
        if let bar = NSApp.mainMenu { walk(bar) }
        check("메뉴 막대 단축키가 서로 겹치지 않음" + (clash.isEmpty ? "" : " (\(clash.joined(separator: ", ")))"), clash.isEmpty)
        w.toggleTop(nil)
        check("맨 위에 고정: 맨 위로 오고 핀 표시, 고른 것은 그대로", names().first == "b.txt" && p.debugPinMarks == ["b.txt"]
                  && p.selectedItems.map(\.name) == ["b.txt"] && p.toast.text == "맨 위에 고정했어요" && fileText().contains("top=b.txt"))
        check("맨 위에 고정: 고정한 것의 메뉴는 풀기", p.topState == true && p.contextMenu(row: 0)?.items.contains { $0.title == "맨 위 고정 풀기" } == true
                  && fileItem.map { w.validateMenuItem($0) && $0.title == "맨 위 고정 풀기" } == true)
        p.sort(by: .name)
        check("맨 위에 고정: 내림차순에서도 맨 위", p.tab.sort.desc && names() == ["b.txt", "계약서 초안.pages", "견적서 2026.pdf", "a.txt"])
        p.sort(by: .size)
        check("맨 위에 고정: 다른 기준에서도 맨 위", names().first == "b.txt")
        p.sort(by: .name)
        p.setStop(.iconM)
        await wait(0.2)
        check("맨 위에 고정: 아이콘 보기에도 핀 표시", p.debugPinMarks == ["b.txt"])
        p.setStop(.list)

        // 여럿을 고르면: 하나라도 고정돼 있지 않으면 모두 고정한다
        p.select(rows: [0, 1])
        check("맨 위에 고정: 일부만 고정돼 있으면 메뉴는 고정", p.topState == false)
        w.toggleTop(nil)
        check("맨 위에 고정: 여럿을 한 번에", p.debugPinMarks == ["a.txt", "b.txt"] && p.toast.text == "2개를 맨 위에 고정했어요")
        pick("a.txt")
        w.toggleTop(nil)
        check("맨 위 고정 풀기", names() == ["b.txt", "a.txt", "견적서 2026.pdf", "계약서 초안.pages"] && p.debugPinMarks == ["b.txt"] && p.toast.text == "맨 위 고정을 풀었어요")

        // 같은 폴더를 연 다른 탭도 함께: 새 탭에서 고정을 풀면 먼저 탭도 바뀐다
        p.newTab(path: work)
        _ = await settle()
        check("맨 위에 고정: 새로 읽은 탭에도 그대로 (폴더에 붙는다)", names().first == "b.txt" && p.debugPinMarks == ["b.txt"])
        pick("b.txt")
        w.toggleTop(nil)
        p.closeTab(p.current)
        await wait(0.2)
        check("맨 위에 고정: 같은 폴더를 연 다른 탭도 함께 바뀜", names() == plain && p.debugPinMarks.isEmpty && !fileText().contains("b.txt"))

        // 이름을 바꾸면 고정이 따라가고, 되돌리면 돌아온다
        pick("b.txt")
        w.toggleTop(nil)
        p.renameSelection()
        p.renaming?.end("z.txt")
        check("맨 위에 고정: 이름을 바꿔도 맨 위", await settle { names().first == "z.txt" } && p.debugPinMarks == ["z.txt"] && fileText().contains("top=z.txt"))
        p.undo(nil)
        check("맨 위에 고정: 이름 바꾸기를 되돌려도 맨 위", await settle { names().first == "b.txt" } && p.debugPinMarks == ["b.txt"] && fileText().contains("top=b.txt"))

        // 폴더 이름이 바뀌면 그 폴더의 고정도 따라간다
        p.go(demo)
        _ = await settle()
        pick("업무")
        p.renameSelection()
        p.renaming?.end("일")
        _ = await settle { names().contains("일") }
        p.go(demo + "/일")
        check("맨 위에 고정: 폴더 이름을 바꿔도 그 안의 고정이 남음", await settle { names().first == "b.txt" } && p.debugPinMarks == ["b.txt"])

        // 압축 파일 안과 고른 것이 없을 때는 메뉴에 없다
        p.select(rows: [])
        check("맨 위에 고정: 고른 것이 없으면 파일 메뉴는 꺼짐, 빈 곳 메뉴에는 없음",
              fileItem.map { !w.validateMenuItem($0) } == true && p.contextMenu(row: nil)?.items.contains { $0.title.contains("맨 위") } == false)
        pick("b.txt")
        w.toggleTop(nil)
        p.go(NSHomeDirectory())
        _ = await settle()
    }

    /// 스크롤해도 목록 위에 남는 고정한 줄 (Windows #122와 같다): 목록을 내리면 고정한 줄이 띠로 남고 나머지는 그 아래로 지나간다.
    /// 띠의 줄을 누르기·두 번 누르기·우클릭·놓기·이름 고치기는 목록의 그 줄에 한 것과 같다. 고정한 것이 목록 높이의 절반을 넘으면 따라오지 않는다
    static func pinBandChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let fm = FileManager.default
        let demo = makeDemoFolder("pinband")
        defer {
            try? fm.removeItem(atPath: demo)
            try? fm.removeItem(atPath: (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-fake-trash-\(getpid())"))
        }
        let dir = demo + "/많이"
        let box = "받는 폴더".decomposedStringWithCanonicalMapping
        try? fm.createDirectory(atPath: dir + "/" + box, withIntermediateDirectories: true)
        for i in 1...80 { fm.createFile(atPath: dir + String(format: "/f%02d.txt", i), contents: Data("x".utf8)) }
        let p = w.panes.active
        if p.tab.stop != .list { p.setStop(.list) }
        let t = p.table
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        func settle(_ ok: () -> Bool = { true }) async -> Bool {
            for _ in 0..<30 {
                if FileDesk.shared.busy == 0 && !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        func pin(_ list: [String]) {
            p.select(rows: IndexSet(list.compactMap { names().firstIndex(of: $0) }))
            w.toggleTop(nil)
        }
        func toBottom() { t.scrollRowToVisible(t.numberOfRows - 1) }
        /// 띠의 그 줄 위를 누르는 이벤트 (창 좌표)
        func mouse(_ row: Int, _ type: NSEvent.EventType, mods: NSEvent.ModifierFlags = [], clicks: Int = 1) -> NSEvent {
            let r = p.pinBand.rows[row].frame
            let at = p.pinBand.convert(NSPoint(x: 60, y: r.maxY - 6), to: nil)
            return NSEvent.mouseEvent(with: type, location: at, modifierFlags: mods, timestamp: 0, windowNumber: w.window?.windowNumber ?? 0,
                                      context: nil, eventNumber: 0, clickCount: clicks, pressure: 1)!
        }
        func click(_ row: Int, mods: NSEvent.ModifierFlags = [], clicks: Int = 1) {
            p.pinBand.mouseDown(with: mouse(row, .leftMouseDown, mods: mods, clicks: clicks))
            p.pinBand.mouseUp(with: mouse(row, .leftMouseUp, mods: mods, clicks: clicks))
        }

        p.go(dir)
        _ = await settle { names().count == 81 }
        pin(["받는 폴더", "f70.txt"])
        _ = await settle()
        check("고정 줄: 고정한 둘이 맨 앞, 맨 위에서는 띠가 숨음 (목록의 그 줄이 제자리에)",
              Array(names().prefix(2)) == ["받는 폴더", "f70.txt"] && t.frozenRows == 2 && t.frozenHeight == 2 * Tok.row && p.pinBand.isHidden)

        toBottom()
        await wait(0.1)
        check("고정 줄: 목록을 내리면 고정한 줄이 열 머리 바로 아래에 띠로 남음",
              !p.pinBand.isHidden && t.visibleTop > 200 && p.pinBand.debugNames == ["받는 폴더", "f70.txt"] && p.debugPinBandGap.map { abs($0) < 0.5 } == true)
        let bottom = t.visibleTop
        t.scrollRowToVisible(0)
        check("고정 줄: 따라오는 줄로 가라고 해도 스크롤하지 않음", t.visibleTop == bottom)
        t.scrollTop(to: t.rect(ofRow: 40).minY - 20)
        t.scrollRowToVisible(40)
        check("고정 줄: 띠에 가린 줄로 가면 띠 바로 아래로", abs(t.visibleTop - (t.rect(ofRow: 40).minY - t.frozenHeight)) < 0.5)

        // 방향키: 따라오는 줄로 올라가도 그대로, 거기서 내려가면 맨 위로
        toBottom()
        await wait(0.1)
        let up = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.numericPad, .function], timestamp: 0, windowNumber: w.window?.windowNumber ?? 0, context: nil,
                                  characters: String(UnicodeScalar(NSUpArrowFunctionKey)!), charactersIgnoringModifiers: String(UnicodeScalar(NSUpArrowFunctionKey)!), isARepeat: false, keyCode: 126)!
        let down = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.numericPad, .function], timestamp: 0, windowNumber: w.window?.windowNumber ?? 0, context: nil,
                                    characters: String(UnicodeScalar(NSDownArrowFunctionKey)!), charactersIgnoringModifiers: String(UnicodeScalar(NSDownArrowFunctionKey)!), isARepeat: false, keyCode: 125)!
        t.selectRowIndexes([2], byExtendingSelection: false)
        let before = t.visibleTop
        t.keyDown(with: up)
        check("고정 줄: ↑로 따라오는 줄에 가도 스크롤은 그대로, 띠의 그 줄이 고른 모습", t.selectedRowIndexes == [1] && t.visibleTop == before && p.pinBand.rows[1].isSelected && !p.pinBand.rows[0].isSelected)
        t.keyDown(with: down)
        check("고정 줄: 거기서 ↓면 바로 다음 줄이 보이게 맨 위로", t.selectedRowIndexes == [2] && t.visibleTop < 0.5 && p.pinBand.isHidden)

        // 띠의 줄 누르기: 그 줄을 고르고 스크롤은 그대로. ⌘는 더하기
        toBottom()
        await wait(0.1)
        let low = t.visibleTop
        click(1)
        check("고정 줄: 띠의 줄을 누르면 그 줄을 고르고 스크롤은 그대로", t.selectedRowIndexes == [1] && t.visibleTop == low && t.window?.firstResponder === t)
        click(0, mods: .command)
        check("고정 줄: ⌘+누르기는 더하기", t.selectedRowIndexes == [0, 1] && p.pinBand.rows[0].isSelected)
        let keepOpen = PaneViewController.openFiles
        var opened: [URL] = []
        PaneViewController.openFiles = { opened += $0 }
        click(1)
        click(1, clicks: 2)
        // 파일 열기는 뒷줄에서 압축 파일인지 읽어 본 뒤에 한다
        let didOpen = await settle { !opened.isEmpty }
        check("고정 줄: 두 번 누르면 연다", didOpen && t.selectedRowIndexes == [1] && opened.map(\.lastPathComponent) == ["f70.txt"])
        PaneViewController.openFiles = keepOpen
        let menu = p.pinBand.menu(for: mouse(0, .rightMouseDown))
        check("고정 줄: 우클릭은 그 줄의 메뉴", t.selectedRowIndexes == [0] && menu?.items.contains { $0.title == "맨 위 고정 풀기" } == true)

        // 놓기: 폴더 줄 위면 그 폴더로(강조), 아니면 지금 폴더로
        let src = demo + "/문서/회의록.md".decomposedStringWithCanonicalMapping
        let onBox = p.pinBand.debugDrop([src], at: NSPoint(x: 60, y: p.pinBand.rows[0].frame.midY))
        let movedIn = await settle { fm.fileExists(atPath: dir + "/" + box + "/" + "회의록.md".decomposedStringWithCanonicalMapping) }
        check("고정 줄: 띠의 폴더 줄에 놓으면 그 폴더로 (그 줄을 강조)", onBox.hot == 0 && onBox.done && movedIn)
        let src2 = demo + "/문서/2026 주간보고.xlsx".decomposedStringWithCanonicalMapping
        let onFile = p.pinBand.debugDrop([src2], at: NSPoint(x: 60, y: p.pinBand.rows[1].frame.midY))
        let movedHere = await settle { names().contains("2026 주간보고.xlsx") }
        check("고정 줄: 파일 줄에 놓으면 지금 폴더로", onFile.hot == nil && onFile.done && movedHere)

        // 이름 고치기: 띠에 칸을 띄우고, 고치는 동안은 맨 위로 가도 띠가 남는다
        toBottom()
        await wait(0.1)
        p.select(rows: [1])
        p.renameSelection()
        check("고정 줄: 띠의 줄 이름 고치기는 띠에 칸이 뜸", p.renaming?.field.superview === p.pinBand && !p.pinBand.isHidden)
        t.scrollToTop()
        check("고정 줄: 고치는 동안은 맨 위로 가도 띠가 남음", !p.pinBand.isHidden)
        p.renaming?.end(nil)
        check("고정 줄: 그만두면 맨 위에서는 띠가 숨음", p.renaming == nil && p.pinBand.isHidden)

        // Page Up·Down은 띠에 가린 만큼 덜 넘긴다
        check("고정 줄: Page Up·Down은 띠 높이만큼 더 남김", p.debugPageKeep.now == p.debugPageKeep.base + t.frozenHeight)

        // 분류를 켜면 '고정됨' 머리글까지 따라온다
        p.setGroup(.name)
        toBottom()
        await wait(0.1)
        check("고정 줄: 분류를 켜면 '고정됨' 머리글까지 따라옴",
              t.frozenRows == 2 && t.frozenHeight == 2 * Tok.row + FileRowView.bandHeight && !p.pinBand.isHidden
                  && p.pinBand.rows.first?.bandText != nil && p.pinBand.rows.first?.bandText == p.debugBands.first?.label)
        p.setGroup(.none)

        // 간단히 보기에는 띠가 없다
        p.setStop(.compact)
        toBottom()
        await wait(0.1)
        check("고정 줄: 간단히 보기에는 따라오지 않음", t.frozenRows == 0 && p.pinBand.isHidden)
        p.setStop(.list)

        // 목록 높이의 절반을 넘게 고정하면 따라오지 않는다
        let many = names().filter { $0.hasPrefix("f") && !$0.hasPrefix("f70") }
        pin(many)
        _ = await settle()
        toBottom()
        await wait(0.1)
        check("고정 줄: 목록 높이의 절반을 넘게 고정하면 함께 스크롤", t.frozenRows == 0 && t.frozenHeight == 0 && p.pinBand.isHidden && t.visibleTop > 200)
        pin(many)
        pin(["받는 폴더", "f70.txt"])
        _ = await settle()
        check("고정 줄: 다 풀면 띠가 없음", t.frozenRows == 0 && p.pinBand.isHidden && !names().isEmpty)
        p.go(NSHomeDirectory())
        _ = await settle()
    }

    /// 트리 보기에서 목록 위에 붙는 폴더 줄 (#225. Windows와 같다): 펼친 폴더 안을 스크롤하면 그 폴더 줄들이 위에 남고, 하위 항목이 끝나면 밀려난다.
    /// 누르면 그 폴더의 제자리로, 두 번 누르면 그 폴더로, ▾는 접고 그 줄을 보인다. 고정한 줄이 있으면 그 아래에 붙는다
    static func folderBandChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let fm = FileManager.default
        let demo = makeDemoFolder("folderband")
        defer {
            try? fm.removeItem(atPath: demo)
            try? fm.removeItem(atPath: (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-fake-trash-\(getpid())"))
        }
        // a › b › c › d(파일 40개), a/b에 파일 30개, 맨 위 단계에 파일 40개
        let dir = demo + "/tree"
        try? fm.createDirectory(atPath: dir + "/a/b/c/d", withIntermediateDirectories: true)
        for i in 1...40 {
            fm.createFile(atPath: dir + String(format: "/a/b/c/d/d%02d.txt", i), contents: Data("x".utf8))
            fm.createFile(atPath: dir + String(format: "/z%02d.txt", i), contents: Data("x".utf8))
            if i <= 30 { fm.createFile(atPath: dir + String(format: "/a/b/m%02d.txt", i), contents: Data("x".utf8)) }
        }
        let p = w.panes.active, t = p.table, band = p.folderBand
        func settle(_ ok: () -> Bool = { true }) async -> Bool {
            for _ in 0..<30 {
                if FileDesk.shared.busy == 0 && !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        func at(_ key: String) -> Int { p.tab.listing?.index(of: key) ?? -1 }
        func open(_ key: String) async {
            p.select(rows: [at(key)])
            _ = p.treeKey(right: true)
            _ = await settle { p.tab.listing.map { l in let i = at(key); return i >= 0 && l[i].expanded } == true }
        }
        /// 그 줄의 위 끝이 목록 위 끝에서 y만큼 아래에 오게
        func scroll(_ row: Int, y: CGFloat = 0) { t.scrollTop(to: t.rect(ofRow: row).minY - y) }
        /// 띠의 i번째 줄 위를 누르는 이벤트 (창 좌표)
        func mouse(_ i: Int, _ type: NSEvent.EventType, mods: NSEvent.ModifierFlags = [], clicks: Int = 1) -> NSEvent {
            let at = band.convert(NSPoint(x: 160, y: band.shown(i).midY), to: nil)
            return NSEvent.mouseEvent(with: type, location: at, modifierFlags: mods, timestamp: 0, windowNumber: w.window?.windowNumber ?? 0,
                                      context: nil, eventNumber: 0, clickCount: clicks, pressure: 1)!
        }
        func click(_ i: Int, mods: NSEvent.ModifierFlags = []) {
            band.mouseDown(with: mouse(i, .leftMouseDown, mods: mods))
            band.mouseUp(with: mouse(i, .leftMouseUp, mods: mods))
        }

        p.newTab(path: dir)
        defer { p.closeTab() }
        _ = await settle { p.tab.listing?.count == 41 }
        p.setStop(.list)
        p.setGroup(.none)
        if !p.tab.tree { p.toggleTree() }
        _ = await settle()
        for key in ["a", dir + "/a/b", dir + "/a/b/c", dir + "/a/b/c/d"] { await open(key) }
        let deep = dir + "/a/b/c/d", file = at(deep + "/d20.txt")
        guard at("a") == 0, at(deep) == 3, file > 3 else { check("붙은 폴더 줄: 시험용 트리", false); return }
        t.scrollToTop()
        await wait(0.1)
        check("붙은 폴더 줄: 맨 위에서는 붙지 않음", band.isHidden && band.rows.isEmpty)

        // 가까운 폴더부터 셋까지 (목록이 낮으면 덜)
        let cap = p.debugStuck(row: file).cap
        let want = Array(["a", "b", "c", "d"].suffix(cap))
        scroll(file)
        await wait(0.1)
        check("붙은 폴더 줄: 폴더 안을 내리면 가까운 폴더 줄이 열 머리 바로 아래에 (\(cap)줄)",
              cap >= 1 && cap <= 3 && !band.isHidden && band.debugNames == want && p.debugFolderBandGap.map { abs($0) < 0.5 } == true
                  && band.shown(cap - 1).maxY == CGFloat(cap) * Tok.row)

        // 키보드로 갈 때 붙은 줄에 가리지 않게
        t.scrollRowToVisible(file)
        check("붙은 폴더 줄: 가린 줄로 가면 붙은 줄 바로 아래로", abs(t.rect(ofRow: file).minY - t.visibleTop - CGFloat(cap) * Tok.row) < 0.5)
        check("붙은 폴더 줄: Page Up·Down은 붙는 줄 높이만큼 더 남김", p.debugPageKeep.now == p.debugPageKeep.base + CGFloat(cap) * Tok.row)

        // ⌘+누르기는 고르기만, 그냥 누르면 제자리로
        p.select(rows: [file])
        let low = t.visibleTop
        click(cap - 1, mods: .command)
        check("붙은 폴더 줄: ⌘+누르기는 고르기만 하고 스크롤은 그대로", t.selectedRowIndexes == [3, file] && t.visibleTop == low && band.rows.last?.isSelected == true)
        click(cap - 1)
        check("붙은 폴더 줄: 누르면 그 폴더를 고르고 제자리로",
              t.selectedRowIndexes == [3] && abs(t.rect(ofRow: 3).minY - t.visibleTop - p.debugStuck(row: 3).room) < 0.5 && t.window?.firstResponder === t)

        // 밀려나기: d의 마지막 파일이 붙은 줄 자리를 반쯤 지나면 마지막 줄이 그만큼 가려진다
        let last = at(deep + "/d40.txt"), slot = CGFloat(cap - 1) * Tok.row
        scroll(last, y: slot - Tok.row / 2)
        await wait(0.1)
        check("붙은 폴더 줄: 하위 항목이 끝나면 마지막 줄이 그만큼 밀려 가려지고 위 줄에 겹치지 않음",
              (cap < 3 || band.rows.count == 3 && abs(band.shown(2).height - Tok.row / 2) < 0.5)
                  && band.rows.indices.allSatisfy { $0 == 0 || band.shown($0).minY >= band.shown($0 - 1).maxY - 0.5 } && band.rows.allSatisfy { $0.superview?.clipsToBounds == true })
        scroll(at("z20.txt"))
        await wait(0.1)
        check("붙은 폴더 줄: 맨 위 단계의 파일로 나오면 사라짐", band.isHidden && band.rows.isEmpty)

        // 놓기: 그 폴더로 (강조)
        scroll(file)
        await wait(0.1)
        let src = demo + "/문서/회의록.md".decomposedStringWithCanonicalMapping
        let dropped = band.debugDrop([src], at: NSPoint(x: 160, y: band.shown(cap - 1).midY))
        let moved = await settle { fm.fileExists(atPath: deep + "/" + "회의록.md".decomposedStringWithCanonicalMapping) }
        check("붙은 폴더 줄: 놓으면 그 폴더로 (그 줄을 강조)", dropped.hot == 3 && dropped.done && moved)
        // 놓은 뒤 폴더 감시가 한 번 더 읽게 한다 (조금 늦게 온다). 다시 읽으면 고른 줄로 스크롤이 움직이니, 0.5초 동안 새로 읽지 않을 때까지 기다린다
        var gen = p.tab.gen, quiet = 0
        for _ in 0..<50 where quiet < 5 {
            await wait(0.1)
            quiet = p.tab.gen == gen && !p.tab.loading ? quiet + 1 : 0
            gen = p.tab.gen
        }

        // 고정한 줄이 있으면 그 아래에
        p.select(rows: [at("z01.txt")])
        w.toggleTop(nil)
        _ = await settle { t.frozenRows == 1 }
        scroll(at(deep + "/d20.txt"))
        await wait(0.1)
        check("붙은 폴더 줄: 맨 위에 고정한 줄 바로 아래에", !p.pinBand.isHidden && !band.isHidden && t.frozenRows == 1
                  && p.debugFolderBandGap.map { abs($0 - Tok.row) < 0.5 } == true && band.debugNames.last == "d")
        p.select(rows: [0])
        w.toggleTop(nil)
        _ = await settle { t.frozenRows == 0 }

        // ▾: 접고 그 줄을 보인다. 이어진 두 번째 누름은 그 자리에 온 다른 줄을 열지 않는다
        scroll(at(deep + "/d20.txt"))
        await wait(0.1)
        let arrow = band.rows.last?.subviews.compactMap { ($0 as? FileCell)?.disclosure }.first
        arrow?.performClick(nil)
        let folded = await settle { p.tab.listing.map { l in let i = at(deep); return i >= 0 && !l[i].expanded } == true }
        let row = at(deep)
        check("붙은 폴더 줄: ▾를 누르면 접고 그 줄이 보임", arrow != nil && folded && t.selectedRowIndexes == [row]
                  && t.rect(ofRow: row).minY >= t.visibleTop + p.debugStuck(row: row).room - 0.5 && t.rect(ofRow: row).maxY <= t.visibleRect.maxY)
        let here = p.tab.path
        let inTable = t.convert(NSPoint(x: 160, y: t.rect(ofRow: at("a")).midY), to: nil)
        func second() -> NSEvent {
            NSEvent.mouseEvent(with: .leftMouseDown, location: inTable, modifierFlags: [], timestamp: 0, windowNumber: w.window?.windowNumber ?? 0,
                               context: nil, eventNumber: 0, clickCount: 2, pressure: 1)!
        }
        t.mouseDown(with: second())
        check("붙은 폴더 줄: ▾를 두 번 눌러도 다른 폴더로 들어가지 않음", p.tab.path == here && t.selectedRowIndexes == [row])

        // 두 번 누르기: 첫 누름에 목록이 움직여도 처음 누른 폴더로 들어간다
        await open(deep)
        scroll(at(deep + "/d20.txt"))
        await wait(0.1)
        click(cap - 1)
        t.mouseDown(with: second())
        let entered = await settle { p.tab.path == deep }
        check("붙은 폴더 줄: 두 번 누르면 처음 누른 폴더로 들어감", entered)
        check("붙은 폴더 줄: 다른 폴더로 가면 띠가 없음", band.isHidden && band.rows.isEmpty)
    }

    /// 아이콘 보기의 맨 위 고정 (Windows #122와 같다): 분류를 켜지 않았으면 고정한 아이콘이 제 줄을 쓰고 나머지는 새 줄에서.
    /// 고정한 아이콘(분류를 켰으면 '고정됨' 머리글까지)은 스크롤해도 위에 남고, 목록 높이의 절반을 넘으면 함께 스크롤한다
    static func iconPinChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let fm = FileManager.default
        let demo = makeDemoFolder("iconpin")
        defer { try? fm.removeItem(atPath: demo) }
        let dir = demo + "/많이"
        try? fm.createDirectory(atPath: dir + "/" + "받는 폴더".decomposedStringWithCanonicalMapping, withIntermediateDirectories: true)
        for i in 1...80 { fm.createFile(atPath: dir + String(format: "/f%02d.txt", i), contents: Data("x".utf8)) }
        let p = w.panes.active
        let g = p.grid
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        func settle(_ ok: () -> Bool = { true }) async -> Bool {
            for _ in 0..<30 {
                if FileDesk.shared.busy == 0 && !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        func pin(_ list: [String]) {
            p.select(rows: IndexSet(list.compactMap { names().firstIndex(of: $0) }))
            w.toggleTop(nil)
        }
        /// 배치가 놓은 자리 (따라오는 동안은 내려 놓은 자리)와 화면의 아이콘 칸이 놓인 자리
        func frame(_ row: Int) -> NSRect { g.flow.layoutAttributesForItem(at: g.indexPath(row: row))?.frame ?? .zero }
        func shown(_ row: Int) -> NSRect? { g.item(at: g.indexPath(row: row))?.view.frame }
        func toEnd() {
            g.scrollTop(to: g.bounds.height)
            g.layoutSubtreeIfNeeded()
        }

        p.go(dir)
        _ = await settle { names().count == 81 }
        p.setStop(.iconM)
        pin(["받는 폴더", "f70.txt"])
        _ = await settle()
        g.layoutSubtreeIfNeeded()
        let pinned0 = frame(0)
        check("아이콘 고정: 분류가 없으면 고정한 둘이 제 줄을 쓰고 나머지는 새 줄에서",
              Array(names().prefix(2)) == ["받는 폴더", "f70.txt"] && g.sections.map(\.count) == [2, 79] && !g.heads && p.debugIconGroups.isEmpty
                  && abs(frame(2).minX - pinned0.minX) < 0.5 && frame(2).minY > frame(1).maxY && p.debugPinMarks == ["받는 폴더", "f70.txt"])
        check("아이콘 고정: 맨 위에서는 제자리 (바탕 없음)", g.flow.bandHeight > 0 && g.flow.shift == 0 && g.isFrozen(row: 1) && !g.isFrozen(row: 2)
                  && !g.flow.layoutAttributesForElements(in: g.visibleRect).contains { $0.representedElementCategory == .decorationView })

        toEnd()
        let top = g.flow.visibleTop, band = g.flow.bandHeight
        check("아이콘 고정: 끝까지 내리면 고정한 아이콘이 보이는 위 끝에 남고 그 뒤에 바탕",
              top > 200 && abs(frame(0).minY - (pinned0.minY + top)) < 0.5 && shown(0).map { abs($0.minY - frame(0).minY) < 0.5 } == true
                  && g.flow.layoutAttributesForElements(in: g.visibleRect).contains { $0.representedElementCategory == .decorationView && abs($0.frame.minY - top) < 0.5 })

        // 띠 위: 고정한 아이콘만 누를 수 있고, 빈 곳 밑으로 지나가는 아이콘은 가려 있다 (셋째 칸은 띠에서 비어 있다)
        let onPin = NSPoint(x: frame(0).midX, y: frame(0).midY)
        let empty = NSPoint(x: frame(4).midX, y: top + band / 2)
        let under = g.flow.layoutAttributesForElements(in: NSRect(x: empty.x - 1, y: empty.y - 1, width: 2, height: 2)).contains { $0.representedElementCategory == .item && $0.indexPath?.section == 1 }
        check("아이콘 고정: 띠 위에서는 띠의 아이콘만 누를 수 있음", under && g.indexPathForItem(at: onPin) == g.indexPath(row: 0) && g.indexPathForItem(at: empty) == nil)
        // 화면의 뷰도 띠가 위다: 누른 곳의 뷰가 고정한 아이콘이고, 빈 곳에서는 밑으로 지나가는 아이콘이 걸리지 않는다
        func hit(_ pt: NSPoint) -> NSView? { g.superview.flatMap { g.hitTest(g.convert(pt, to: $0)) } }
        let pinView = g.item(at: g.indexPath(row: 0))?.view
        let underViews = g.visibleItems().filter { g.indexPath(for: $0)?.section == 1 }.map(\.view)
        check("아이콘 고정: 화면에서도 띠가 위 (고정한 아이콘이 걸리고 빈 곳 밑의 아이콘은 걸리지 않음)",
              pinView.map { pv in hit(onPin)?.isDescendant(of: pv) == true } == true && hit(empty).map { h in !underViews.contains { h.isDescendant(of: $0) } } == true)
        check("아이콘 고정: 띠의 폴더 아이콘에 놓을 수 있고 띠의 빈 곳에는 놓지 않음",
              g.flow.layoutAttributesForDropTarget(at: onPin)?.indexPath == g.indexPath(row: 0) && g.flow.layoutAttributesForDropTarget(at: empty) == nil)

        // 고르기: 따라오는 아이콘으로 가라고 하면 스크롤하지 않고, 다른 아이콘은 띠 아래로 보이게
        g.scrollToItems(at: [g.indexPath(row: 1)], scrollPosition: .nearestHorizontalEdge)
        check("아이콘 고정: 따라오는 아이콘으로 가라고 해도 스크롤하지 않음", g.flow.visibleTop == top)
        g.scrollToItems(at: [g.indexPath(row: 2)], scrollPosition: .nearestHorizontalEdge)
        g.layoutSubtreeIfNeeded()
        check("아이콘 고정: 띠에 가린 아이콘으로 가면 띠 아래로", g.flow.visibleTop < top && frame(2).minY >= g.flow.visibleTop + band - 0.5)

        // 방향키: 띠 바로 아래 줄로 올라가면 그 줄이 띠에 가리지 않게
        toEnd()
        let cols = (2..<names().count).filter { abs(frame($0).minY - frame(2).minY) < 0.5 }.count
        let bandBottom = g.flow.visibleTop + band
        if let r = (2 + cols..<names().count).first(where: { frame($0).minY >= bandBottom && frame($0 - cols).minY < bandBottom }) {
            w.window?.makeFirstResponder(g)
            p.select(rows: [r])
            let up = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.numericPad, .function], timestamp: 0, windowNumber: w.window?.windowNumber ?? 0, context: nil,
                                      characters: String(UnicodeScalar(NSUpArrowFunctionKey)!), charactersIgnoringModifiers: String(UnicodeScalar(NSUpArrowFunctionKey)!), isARepeat: false, keyCode: 126)!
            g.keyDown(with: up)
            g.layoutSubtreeIfNeeded()
            check("아이콘 고정: ↑로 띠에 가린 줄에 가면 띠 아래로 보이게", p.selectedRows == [r - cols] && frame(r - cols).minY >= g.flow.visibleTop + band - 0.5)
        } else {
            check("아이콘 고정: ↑로 띠에 가린 줄에 가면 띠 아래로 보이게 (띠 바로 아래 줄을 찾음)", false)
        }

        // 이름 고치기: 칸은 격자 밖에 띄워 스크롤해도 아이콘과 함께 제자리
        toEnd()
        p.select(rows: [1])
        p.renameSelection()
        let field = p.renaming?.field
        let fieldAt = field.map { $0.convert($0.bounds, to: nil) } ?? .zero
        let iconAt = g.item(at: g.indexPath(row: 1)).map { $0.view.convert($0.view.bounds, to: nil) } ?? .zero
        check("아이콘 고정: 따라오는 아이콘의 이름 고치기 칸은 격자 밖, 그 아이콘 아래",
              p.renaming?.item.name == "f70.txt" && field?.superview === p.gridHost && abs(fieldAt.midX - iconAt.midX) < 1 && fieldAt.minY >= iconAt.minY - 1 && fieldAt.maxY <= iconAt.maxY + 1)
        p.renaming?.end(nil)

        // 분류를 켜면 '고정됨' 머리글까지 따라온다
        p.setGroup(.kind)
        _ = await settle()
        g.layoutSubtreeIfNeeded()
        toEnd()
        let head = g.supplementaryView(forElementKind: NSCollectionView.elementKindSectionHeader, at: IndexPath(item: 0, section: 0)) as? IconGroupHead
        check("아이콘 고정: 분류를 켜면 '고정됨' 머리글까지 따라옴",
              g.heads && g.pinCount == 2 && g.flow.bandHeight > band && head?.text == p.debugIconGroups.first?.label && head.map { abs($0.frame.minY - g.flow.visibleTop) < 0.5 } == true)
        p.setGroup(.none)
        _ = await settle()

        // 목록 높이의 절반을 넘게 고정하면 따라오지 않는다 (모두 고정하면 한 구역)
        let rest = names().filter { $0.hasPrefix("f") && $0 != "f70.txt" }
        pin(rest)
        _ = await settle()
        g.layoutSubtreeIfNeeded()
        check("아이콘 고정: 목록 높이의 절반을 넘게 고정하면 함께 스크롤", g.pinCount == 81 && g.sections.map(\.count) == [81] && g.flow.bandHeight == 0 && !g.isFrozen(row: 0))
        pin(rest)
        pin(["받는 폴더", "f70.txt"])
        _ = await settle()
        check("아이콘 고정: 다 풀면 한 구역", g.sections.isEmpty && g.pinCount == 0 && g.flow.bandHeight == 0 && p.debugPinMarks.isEmpty)
        p.setStop(.list)
        p.go(NSHomeDirectory())
        _ = await settle()
    }

    /// 분류 방법: 목록을 묶음으로 나누고 묶음의 첫 줄 위에 머리글 띠를 붙인다. 머리글은 줄이 아니다:
    /// 고르기·방향키가 건너뛰고, 누르면 빈 곳처럼 선택이 풀린다. 고정한 것은 '고정됨' 한 묶음
    static func groupChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("group")
        defer { try? FileManager.default.removeItem(atPath: demo) }
        let fm = FileManager.default
        for name in ["a.txt", "b.txt", "c.md"] { fm.createFile(atPath: demo + "/" + name, contents: Data("x".utf8)) }
        let p = w.panes.active
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        func bands() -> [String] { p.debugBands.map { "\($0.row):\($0.label)" } }
        func settle(_ ok: () -> Bool = { true }) async -> Bool {
            for _ in 0..<30 {
                if FileDesk.shared.busy == 0 && !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        p.go(demo)
        _ = await settle()
        let groupMenu = NSApp.mainMenu?.items.compactMap { $0.submenu?.items.first { $0.title == "분류 방법" }?.submenu }.first
        func item(_ title: String) -> NSMenuItem? { groupMenu?.items.first { $0.title == title } }
        check("분류 방법 메뉴: 없음이 맨 앞, 지금 것에 표시", groupMenu?.items.map(\.title) == ["없음", "", "이름", "수정한 날짜", "만든 날짜", "크기", "종류"]
                  && item("없음").map { w.validateMenuItem($0) && $0.state == .on } == true && bands().isEmpty)
        let blank = p.contextMenu(row: nil)?.items.first { $0.title == "분류 방법" }?.submenu
        check("빈 곳 우클릭: 분류 방법", blank?.items.map(\.title) == groupMenu?.items.map(\.title))

        if let kind = item("종류") { w.groupBy(kind) }
        check("종류로 분류: 묶음마다 머리글, 폴더가 먼저", p.tab.sort == SortOrder(group: .kind)
                  && names() == ["문서", "사진", "업무", "c.md", "a.txt", "b.txt"] && bands() == ["0:폴더", "3:MD 파일", "4:TXT 파일"]
                  && item("종류").map { w.validateMenuItem($0) && $0.state == .on } == true)
        let (first, second) = (p.debugRowRects(0), p.debugRowRects(1))
        check("머리글 띠: 묶음의 첫 줄만 키가 크고, 칸은 띠 아래", first.row.height == Tok.row + FileRowView.bandHeight && second.row.height == Tok.row
                  && first.cell.height == Tok.row && first.cell.minY == first.row.minY + FileRowView.bandHeight)
        check("머리글 띠를 누르면 줄이 아님 (빈 곳처럼)", p.debugRow(at: NSPoint(x: 40, y: first.row.minY + 6)) == nil
                  && p.debugRow(at: NSPoint(x: 40, y: first.cell.midY)) == 0 && p.debugRow(at: NSPoint(x: 40, y: second.row.midY)) == 1)

        // 방향키는 머리글을 건너뛴다 (머리글은 줄이 아니다): 폴더 묶음의 끝에서 아래로 가면 다음 묶음의 첫 항목
        p.select(rows: [2])
        let down = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.numericPad, .function], timestamp: 0, windowNumber: w.window?.windowNumber ?? 0, context: nil,
                                    characters: String(UnicodeScalar(NSDownArrowFunctionKey)!), charactersIgnoringModifiers: String(UnicodeScalar(NSDownArrowFunctionKey)!), isARepeat: false, keyCode: 125)!
        p.table.keyDown(with: down)
        check("방향키: 다음 묶음의 첫 항목으로", p.selectedItems.map(\.name) == ["c.md"])
        p.renameSelection()
        let editor = p.renaming?.field.frame ?? .zero, row3 = p.debugRowRects(3)
        check("이름 고치기 칸: 머리글 띠 아래 그 줄에", p.renaming != nil && editor.minY >= row3.cell.minY - 4 && editor.maxY <= row3.cell.maxY + 4)
        p.renaming?.end(nil)

        // 묶음 안의 차례는 정렬 기준이 정하고, 같은 것을 보는 기준이면 묶음의 차례도 방향을 따른다
        p.sort(by: .name)
        check("분류한 채로 이름 내림차순: 묶음 안이 뒤집힘", p.tab.sort == SortOrder(key: .name, desc: true, group: .kind)
                  && names() == ["업무", "사진", "문서", "c.md", "b.txt", "a.txt"] && bands() == ["0:폴더", "3:MD 파일", "4:TXT 파일"])
        p.sort(by: .name)

        // 고정한 것은 '고정됨' 한 묶음으로 맨 위
        p.select(rows: [names().firstIndex(of: "b.txt") ?? 0])
        w.toggleTop(nil)
        check("분류와 고정: 고정한 것은 '고정됨' 묶음", names().first == "b.txt" && bands() == ["0:고정됨", "1:폴더", "4:MD 파일", "5:TXT 파일"]
                  && p.selectedItems.map(\.name) == ["b.txt"])
        w.toggleTop(nil)

        // 날짜로 분류: 방금 만든 것들은 모두 '오늘'
        if let byDate = item("수정한 날짜") { w.groupBy(byDate) }
        check("수정한 날짜로 분류: 방금 만든 것은 '오늘'", bands() == ["0:오늘"])

        // 간단히 보기는 묶음을 순서로만 보인다 (머리글 없음). 다시 목록으로 오면 머리글이 돌아온다
        if let kind = item("종류") { w.groupBy(kind) }
        p.setStop(.compact)
        check("간단히 보기: 머리글 없이 순서만", bands().isEmpty && names() == ["문서", "사진", "업무", "c.md", "a.txt", "b.txt"] && p.debugRowRects(0).row.height == Tok.row)
        p.setStop(.list)
        check("목록 보기로 돌아오면 머리글도", bands() == ["0:폴더", "3:MD 파일", "4:TXT 파일"])

        // 아이콘 보기: 묶음마다 구역과 머리글. 줄 번호(항목 번호)는 그대로라 고르기·이름 고치기·핀이 같은 항목을 가리킨다
        p.setStop(.iconM)
        await wait(0.3)
        let groups = p.debugIconGroups
        check("아이콘 보기: 묶음마다 머리글과 그 묶음의 항목", groups.map(\.label) == ["폴더", "MD 파일", "TXT 파일"] && groups.map(\.count) == [3, 1, 2])
        p.select(rows: [4])
        check("아이콘 보기: 묶음을 넘어 고른 항목이 그 항목", p.selectedRows == [4] && p.selectedItems.map(\.name) == ["a.txt"] && p.debugIconName(row: 4) == "a.txt" && p.debugIconName(row: 3) == "c.md")
        p.select(rows: [1, 5])
        check("아이콘 보기: 여러 묶음에 걸쳐 고르기", p.selectedRows == [1, 5] && p.selectedItems.map { $0.name.precomposedStringWithCanonicalMapping } == ["사진", "b.txt"])
        p.select(rows: [5])
        w.toggleTop(nil)
        await wait(0.3)
        check("아이콘 보기: 고정한 것은 '고정됨' 묶음에 핀과 함께", p.debugIconGroups.map(\.label) == ["고정됨", "폴더", "MD 파일", "TXT 파일"] && p.debugPinMarks == ["b.txt"]
                  && p.selectedItems.map(\.name) == ["b.txt"] && p.debugIconName(row: 0) == "b.txt")
        w.toggleTop(nil)
        await wait(0.2)
        p.select(rows: [3])
        p.renameSelection()
        check("아이콘 보기: 이름 고치기 칸이 그 항목에", p.renaming?.item.name == "c.md" && p.renaming?.field.stringValue == "c.md")
        p.renaming?.end(nil)
        if let none = item("없음") { w.groupBy(none) }
        await wait(0.2)
        check("아이콘 보기: 분류를 끄면 머리글 없이 한 구역", p.debugIconGroups.isEmpty && names() == ["문서", "사진", "업무", "a.txt", "b.txt", "c.md"] && p.debugIconName(row: 4) == "b.txt" && p.debugIconName(row: 5) == "c.md")
        if let kind = item("종류") { w.groupBy(kind) }
        p.setStop(.list)

        // 저장: 분류는 정렬 값에 함께 적힌다 (세션 형식 그대로). 다시 켠 창에서도 그대로
        w.saveNow()
        let again = MainWindowController(persists: false)
        await wait(0.4)
        check("분류 방법: 다시 켜도 그대로", again.panes.active.tab.sort == SortOrder(group: .kind) && again.panes.active.tab.path == demo)
        again.window?.close()

        // 읽는 사이에 분류를 바꿔도, 읽기가 끝난 목록이 바꾼 순서로 보인다
        if let none = item("없음") { w.groupBy(none) }
        p.go(demo + "/문서".decomposedStringWithCanonicalMapping)
        p.setGroup(.kind)
        check("읽는 도중에 바꾼 분류가 읽은 뒤에 보임", await settle { p.tab.listing?.path.hasSuffix(demo) == false } && bands() == ["0:MD 파일", "1:XLSX 파일"])
        p.go(demo)
        _ = await settle { names().count == 6 }

        if let none = item("없음") { w.groupBy(none) }
        check("분류 없음으로: 머리글이 사라지고 줄 높이가 돌아옴", bands().isEmpty && p.tab.sort == SortOrder() && p.debugRowRects(0).row.height == Tok.row)
        p.go(NSHomeDirectory())
        _ = await settle()
    }

    /// 압축 파일: 폴더처럼 들어가 하위 폴더를 열고, 안은 읽기만 하고(붙여넣기·새 폴더는 알림), 훑어보기는 막고,
    /// 파일 열기와 복사는 임시 폴더에 꺼낸 뒤에 한다. zip은 맥의 ditto로 임시 폴더에 만든다
    static func archiveChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("archive")
        let zip = (demo as NSString).appendingPathComponent("자료.zip".decomposedStringWithCanonicalMapping)
        var extracted: [String] = []
        defer {
            try? FileManager.default.removeItem(atPath: demo)
            for e in extracted { try? FileManager.default.removeItem(atPath: (e as NSString).deletingLastPathComponent) }
        }
        let ditto = Process()
        ditto.executableURL = URL(fileURLWithPath: "/usr/bin/ditto")
        ditto.arguments = ["-c", "-k", "--norsrc", "--keepParent", (demo as NSString).appendingPathComponent("문서".decomposedStringWithCanonicalMapping), zip]
        try? ditto.run()
        ditto.waitUntilExit()
        check("압축: 시험 zip을 만듦 (ditto)", ditto.terminationStatus == 0 && FileManager.default.fileExists(atPath: zip))

        let p = w.panes.active
        func names() -> [String] { p.tab.listing.map { l in (0..<l.count).map { l.name(at: $0).precomposedStringWithCanonicalMapping } } ?? [] }
        func select(_ name: String) {
            guard let l = p.tab.listing, let i = (0..<l.count).first(where: { l.name(at: $0).precomposedStringWithCanonicalMapping == name }) else { return }
            p.table.selectRowIndexes([i], byExtendingSelection: false)
        }
        func at(_ path: String) -> Bool { p.tab.path.precomposedStringWithCanonicalMapping == path.precomposedStringWithCanonicalMapping }
        func until(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<40 {
                if !p.tab.loading && ok() { return true }
                await wait(0.1)
            }
            return false
        }
        var opened: [URL] = []
        let keepOpen = PaneViewController.openFiles
        PaneViewController.openFiles = { opened += $0 }
        defer { PaneViewController.openFiles = keepOpen }

        p.go(demo)
        _ = await until { names().contains("자료.zip") }
        select("자료.zip")
        p.openSelection()
        check("압축: 열면 폴더처럼 들어감", await until { at(zip) && names() == ["문서"] })
        check("압축: 안은 읽기만 (파일 작업 꺼짐)", p.inArchive && !p.canChangeFiles)
        select("문서")
        p.openSelection()
        check("압축: 안의 폴더 열기", await until { at(zip + "/문서") && names().contains("회의록.md") })

        select("회의록.md")
        if QLPreviewPanel.sharedPreviewPanelExists() { QLPreviewPanel.shared().orderOut(nil) }
        await wait(0.3)
        if QLPreviewPanel.sharedPreviewPanelExists() && QLPreviewPanel.shared().isVisible {
            // 맥이 잠겨 있으면 훑어보기 판이 닫히지 않는다: 이때는 막는 것을 볼 수 없다
            print("건너뜀  압축: Space 훑어보기 막기 (훑어보기 판이 닫히지 않음. 맥이 잠겼을 때)")
        } else {
            p.toggleQuickLook()
            await wait(0.3)
            let looked = QLPreviewPanel.sharedPreviewPanelExists() && QLPreviewPanel.shared().isVisible
            check("압축: Space 훑어보기는 막고 알림", !looked && p.toast.text == Archive.noLook)
        }

        p.openSelection()
        check("압축: 파일 열기는 꺼낸 뒤 엶", await until { opened.count == 1 })
        extracted += opened.map(\.path)
        let out = opened.first?.path ?? ""
        var buf = [CChar](repeating: 0, count: Int(PATH_MAX))
        let realTemp = realpath(NSTemporaryDirectory(), &buf) != nil ? buf.withUnsafeBufferPointer { String(cString: $0.baseAddress!) } : NSTemporaryDirectory()
        check("압축: 꺼낸 것은 임시 폴더에, 내용 그대로",
              out.hasPrefix(realTemp) && out.precomposedStringWithCanonicalMapping.hasSuffix("/회의록.md") && (try? String(contentsOfFile: out, encoding: .utf8)) == "x")

        FileClipboard.board.clearContents()
        p.copy(nil)
        check("압축: ⌘C는 꺼낸 것을 클립보드에", await until { FileClipboard.read().first?.precomposedStringWithCanonicalMapping.hasSuffix("/회의록.md") == true })
        extracted += FileClipboard.read()
        p.paste(nil)
        check("압축: 안에 붙여넣기는 막고 알림", p.toast.text == Archive.readOnly && FileDesk.shared.busy == 0)
        w.newFolder(nil)
        check("압축: 새 폴더도 막고 알림", p.toast.text == Archive.readOnly && names() == ["2026 주간보고.xlsx", "회의록.md"])

        p.goUp()
        _ = await until { at(zip) }
        p.goUp()
        check("압축: 위로 두 번이면 밖, 압축 파일을 고름", await until { at(demo) } && p.selectedItems.first?.name.precomposedStringWithCanonicalMapping == "자료.zip" && p.canChangeFiles)
        p.paste(nil)
        check("압축: 꺼낸 파일을 밖에 붙여넣기", await until { FileDesk.shared.busy == 0 && names().contains("회의록.md") })

        // 압축하기·압축 풀기: 우클릭과 파일 메뉴, 만든 것 고르기, 되돌리기
        func menu(_ title: String) -> NSMenuItem? { p.contextMenu(row: p.selectedRows.first)?.items.first { $0.title == title } }
        func bar(_ action: Selector) -> NSMenuItem? { NSApp.mainMenu?.items.compactMap { $0.submenu?.items.first { $0.action == action } }.first }
        func picked() -> [String] { p.selectedItems.map { $0.name.precomposedStringWithCanonicalMapping } }
        let (zipBar, unzipBar) = (bar(#selector(MainWindowController.zipSelection(_:))), bar(#selector(MainWindowController.unzipSelection(_:))))
        select("사진")
        check("압축하기: 우클릭과 파일 메뉴에 있고, 폴더에는 압축 풀기가 없음",
              menu("압축하기")?.isEnabled == true && menu("압축 풀기") == nil && zipBar.map { w.validateMenuItem($0) } == true && unzipBar.map { w.validateMenuItem($0) } == false)
        if let item = menu("압축하기") { _ = NSApp.sendAction(item.action!, to: item.target, from: item) }
        check("압축하기: 같은 폴더에 zip을 만들고 고름", await until { FileDesk.shared.busy == 0 && picked() == ["사진.zip"] })
        check("압축하기: 알림과 되돌리기 단추", p.toast.text == "압축했어요 · 사진.zip" && p.toast.debugHasUndo && FileDesk.shared.undoName == "압축")
        check("압축 풀기: 압축 파일을 고르면 두 메뉴에", menu("압축 풀기")?.isEnabled == true && unzipBar.map { w.validateMenuItem($0) } == true && unzipBar?.title == "압축 풀기")
        if let item = menu("압축 풀기") { _ = NSApp.sendAction(item.action!, to: item.target, from: item) }
        check("압축 풀기: 같은 이름이 있으면 번호를 붙이고 고름", await until { FileDesk.shared.busy == 0 && picked() == ["사진 2"] })
        let photo = (demo as NSString).appendingPathComponent("사진 2/제주/바다.jpg")
        check("압축 풀기: 속까지 그대로", (try? String(contentsOfFile: photo, encoding: .utf8)) == "x" && p.toast.text == "압축을 풀었어요 · 사진 2")
        p.undo(nil)
        check("압축 풀기 되돌리기: 푼 것만 휴지통으로", await until { FileDesk.shared.busy == 0 && !names().contains("사진 2") } && names().contains("사진.zip") && names().contains("사진"))
        select("사진.zip")
        p.openSelection()
        _ = await until { p.inArchive }
        check("압축 풀기: 압축 파일 안에서는 빈 곳 메뉴와 파일 메뉴에 ‘이 압축 파일 풀기’",
              p.contextMenu(row: nil)?.items.contains { $0.title == "이 압축 파일 풀기" } == true && unzipBar.map { w.validateMenuItem($0) } == true && unzipBar?.title == "이 압축 파일 풀기")
        w.zipSelection(nil)
        w.unzipSelection(nil)
        check("압축 풀기: 압축 파일 안에서 눌러도 밖에 풂", await until { FileDesk.shared.busy == 0 && p.toast.text == "압축을 풀었어요 · 사진 2" } && p.inArchive)
        p.goUp()
        check("압축 풀기: 밖에 푼 것이 있음", await until { at(demo) && names().contains("사진 2") })
        p.undo(nil)
        p.undo(nil)
        check("압축 되돌리기: 만든 것이 모두 휴지통으로", await until { FileDesk.shared.busy == 0 && !names().contains("사진.zip") && !names().contains("사진 2") } && names().contains("사진"))

        p.go(NSHomeDirectory())
        _ = await until { true }
    }

    /// 그 이름의 줄 하나를 고른다 (한글은 합친 꼴로 맞춰 본다)
    @discardableResult
    static func pick(_ name: String, in p: PaneViewController) -> Bool {
        guard let l = p.tab.listing, let i = (0..<l.count).first(where: { l.name(at: $0).precomposedStringWithCanonicalMapping == name }) else { return false }
        p.select(rows: [i])
        return true
    }

    /// 시험에 쓸 작은 그림 (PNG)
    /// 짧은 소리 파일 (3초의 조용한 소리. 8kHz, 16비트, 한 줄)
    static func demoWAV() -> Data {
        let samples = 24000
        var d = Data()
        func u32(_ v: UInt32) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
        func u16(_ v: UInt16) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
        d.append(contentsOf: Array("RIFF".utf8)); u32(UInt32(36 + samples * 2)); d.append(contentsOf: Array("WAVEfmt ".utf8))
        u32(16); u16(1); u16(1); u32(8000); u32(16000); u16(2); u16(16)
        d.append(contentsOf: Array("data".utf8)); u32(UInt32(samples * 2))
        d.append(Data(count: samples * 2))
        return d
    }

    /// 짧은 동영상 파일 (1초, 160×120, 차츰 밝아지는 회색). 맥의 기능으로 만든다
    static func makeDemoMOV(_ path: String) async -> Bool {
        try? FileManager.default.removeItem(atPath: path)
        guard let writer = try? AVAssetWriter(outputURL: URL(fileURLWithPath: path), fileType: .mov) else { return false }
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: 160, AVVideoHeightKey: 120])
        let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA, kCVPixelBufferWidthKey as String: 160, kCVPixelBufferHeightKey as String: 120,
        ])
        writer.add(input)
        guard writer.startWriting() else { return false }
        writer.startSession(atSourceTime: .zero)
        for f in 0..<15 {
            var made: CVPixelBuffer?
            CVPixelBufferCreate(nil, 160, 120, kCVPixelFormatType_32BGRA, nil, &made)
            guard let buffer = made else { return false }
            CVPixelBufferLockBaseAddress(buffer, [])
            memset(CVPixelBufferGetBaseAddress(buffer), Int32(40 + f * 12), CVPixelBufferGetDataSize(buffer))
            CVPixelBufferUnlockBaseAddress(buffer, [])
            for _ in 0..<100 where !input.isReadyForMoreMediaData { try? await Task.sleep(nanoseconds: 10_000_000) }
            if !adaptor.append(buffer, withPresentationTime: CMTime(value: CMTimeValue(f), timescale: 15)) { return false }
        }
        input.markAsFinished()
        await writer.finishWriting()
        return writer.status == .completed
    }

    static func demoPNG() -> Data {
        let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 64, pixelsHigh: 48, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        NSColor.systemTeal.setFill()
        NSRect(x: 0, y: 0, width: 64, height: 48).fill()
        NSColor.systemOrange.setFill()
        NSBezierPath(ovalIn: NSRect(x: 20, y: 12, width: 24, height: 24)).fill()
        NSGraphicsContext.restoreGraphicsState()
        return rep.representation(using: .png, properties: [:]) ?? Data()
    }

    /// 미리 보기 카드: 미리 볼 수 있는 파일 하나를 고르면 옆 칸(칸이 하나면 그 칸)의 오른쪽 아래에 뜬다
    /// 오른쪽 미리 보기 창 ⌥P (Windows Alt+P와 같다): 칸들 오른쪽 끝, 고른 것을 따라감, 고정(이름이 바뀌면 따라가고 없어지면 풂), 열기, 카드는 뜨지 않음, 작업 공간에 저장
    static func previewPaneChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("pane")
        let fm = FileManager.default
        defer { try? fm.removeItem(atPath: demo) }
        for (name, body) in [("가.txt", "가나다"), ("나.txt", "라마바")] { fm.createFile(atPath: demo + "/" + name, contents: Data(body.utf8)) }
        try? fm.createDirectory(atPath: demo + "/폴더", withIntermediateDirectories: true)
        let p = w.panes.active, pane = w.panes.previewPane
        let before = p.tab.path
        func settle() async { for _ in 0..<30 where p.tab.loading { await wait(0.1) } }
        p.go(demo)
        await settle()

        let item = NSApp.mainMenu?.items.first { $0.title == "보기" }?.submenu?.items.first { $0.action == #selector(MainWindowController.togglePreviewPane(_:)) }
        check("미리 보기 창: 보기 메뉴의 미리 보기 창 ⌥P", item?.title == "미리 보기 창" && item?.keyEquivalent == "p" && item?.keyEquivalentModifierMask == .option)
        check("미리 보기 창: 처음에는 닫혀 있음", !w.panes.previewOpen && pane.isHidden)
        let wide = p.view.frame.width
        w.togglePreviewPane(nil)
        await wait(0.2)
        let r = w.panes.previewRect ?? .zero
        check("미리 보기 창: ⌥P로 칸들 오른쪽 끝에 열림 (너비 340, 칸은 그만큼 좁아짐)", w.panes.previewOpen && !pane.isHidden && pane.frame == r
              && r.width == PreviewPaneView.width(in: r.maxX - w.panes.area.minX) && p.view.frame.maxX + Tok.gap <= r.minX + 0.5 && p.view.frame.width < wide)
        p.select(rows: [])
        w.panes.updateCard()
        check("미리 보기 창: 고른 것이 없으면 안내 글", pane.debugEmpty && pane.item == nil)
        _ = pick("가.txt", in: p)
        await wait(0.2)
        check("미리 보기 창: 고른 파일의 이름·종류·크기와 훑어보기", pane.debugName == "가.txt" && pane.debugDetail.hasSuffix("9 B")
              && pane.debugLooking?.lastPathComponent.precomposedStringWithCanonicalMapping == "가.txt" && !pane.debugEmpty)
        check("미리 보기 창: 열려 있으면 미리 보기 카드는 뜨지 않음", w.panes.debugCardHost == nil)
        if let l = p.tab.listing { p.select(rows: IndexSet(0..<l.count)) }
        w.panes.updateCard()
        check("미리 보기 창: 여럿 고르면 마지막으로 고른 줄", pane.item != nil)

        // 고정: 다른 것을 골라도 그대로. 이름이 바뀌면 따라가고, 휴지통에 가면 풀린다
        _ = pick("가.txt", in: p)
        w.panes.updateCard()
        pane.debugPressPin()
        check("미리 보기 창: 핀으로 고정 (단추가 켜짐, 저장할 화면에 적힘)", pane.pinned && pane.debugPinOn
              && w.panes.screen.preview == PreviewSpot(on: true, pin: demo + "/가.txt"))
        _ = pick("나.txt", in: p)
        await wait(0.2)
        check("미리 보기 창: 고정하면 다른 것을 골라도 그 파일", pane.debugName == "가.txt")
        try? fm.moveItem(atPath: demo + "/가.txt", toPath: demo + "/다.txt")
        check("미리 보기 창: 창이 다시 맞추기 전에 저장해도 고정은 새 이름 (책갈피로 찾는다)", w.panes.screen.preview?.pin == demo + "/다.txt")
        w.panes.updateCard()
        check("미리 보기 창: 고정한 파일의 이름이 바뀌면 따라감", pane.pinned && pane.debugName.precomposedStringWithCanonicalMapping == "다.txt")
        try? fm.removeItem(atPath: demo + "/다.txt")
        w.panes.updateCard()
        check("미리 보기 창: 고정한 파일이 없어지면 고정을 풀고 고른 것으로", !pane.pinned && !pane.debugPinOn && pane.debugName == "나.txt")
        pane.debugPressPin()
        pane.debugPressPin()
        check("미리 보기 창: 핀을 다시 누르면 풀림", !pane.pinned && w.panes.screen.preview == PreviewSpot(on: true, pin: nil))

        // 저장: 작업 공간에 열림·고정이 적히고 다시 읽힌다 (세션의 preview·pin. Windows와 같은 자리)
        pane.debugPressPin()
        w.store.follow(w.panes.screen)
        check("미리 보기 창: 작업 공간에 열림과 고정이 적힘", w.store.screen(w.store.current)?.preview == PreviewSpot(on: true, pin: demo + "/나.txt"))
        pane.debugPressPin()

        // 열기: 파일은 기본 앱(가짜 여는 길), 폴더는 지금 칸에서
        var opened: [URL] = []
        let realOpen = PaneViewController.openFiles
        PaneViewController.openFiles = { opened = $0 }
        pane.debugPressOpen()
        PaneViewController.openFiles = realOpen
        check("미리 보기 창: 열기 단추는 파일을 기본 앱으로", opened.map(\.lastPathComponent) == ["나.txt"])
        _ = pick("폴더", in: p)
        w.panes.updateCard()
        pane.debugPressOpen()
        await settle()
        check("미리 보기 창: 폴더는 지금 칸에서 엶", p.tab.path == demo + "/폴더")

        // 시작 화면에서는 보일 것이 없다
        p.newTab(path: PaneTab.startPath)
        await wait(0.2)
        check("미리 보기 창: 시작 화면에서는 안내 글", pane.debugEmpty)
        p.closeTab()
        await wait(0.2)

        w.togglePreviewPane(nil)
        await wait(0.2)
        check("미리 보기 창: 다시 ⌥P로 닫히고 칸이 제 너비로", !w.panes.previewOpen && pane.isHidden && abs(p.view.frame.width - wide) < 0.5
              && w.panes.screen.preview == PreviewSpot(on: false, pin: nil))
        p.go(before)
        await settle()
    }

    static func cardChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("card")
        let fm = FileManager.default
        fm.createFile(atPath: (demo as NSString).appendingPathComponent("그림.png"), contents: demoPNG())
        fm.createFile(atPath: (demo as NSString).appendingPathComponent("표.xlsx"), contents: Data("x".utf8))
        let p = w.panes.active
        let card = w.panes.card
        let before = (layout: w.panes.layout, path: p.tab.path, stop: p.tab.stop)
        func layout(_ l: PaneLayout) async {
            let item = NSMenuItem()
            item.tag = l.rawValue
            w.setLayout(item)
            await wait(0.5)
        }
        func until(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<40 {
                if ok() { return true }
                await wait(0.1)
            }
            return ok()
        }
        await layout(.one)
        p.setStop(.list)
        p.go(demo)
        await wait(0.6)
        check("카드: 고른 것이 없으면 없음", card.isHidden)
        let wide = p.view.bounds.width >= 288 + 24 * 2 + 200
        pick("그림.png", in: p)
        await wait(0.2)
        let body = p.view.convert(p.bodyRect, to: w.panes.view)
        if wide {
            check("카드: 그림 하나를 고르면 뜸 (칸이 하나면 그 칸에)", !card.isHidden && w.panes.debugCardHost == 0)
            check("카드: 칸의 오른쪽 아래에, 가장자리에서 24 띄워", abs(card.frame.maxX - (body.maxX - 24)) < 1 && abs(card.frame.maxY - (body.maxY - 24)) < 1 && abs(card.frame.width - 288) < 1)
            check("카드: 이름과 종류·크기", card.debugName == "그림.png" && card.debugDetail.contains(" · ") && card.debugDetail.hasSuffix(Fmt.bytes(UInt64(demoPNG().count))))
            check("카드: 그림이 그려짐 (맥이 만든 미리 보기 그림)", await until { card.hasImage })
            // 크게 보기: 그림·글 자리를 누르면 놓인 칸을 채운다 (지금 칸이면 이름 자리 200은 남긴다. 자리 규칙은 공용 코드)
            check("카드: 그림 자리의 이름표는 '크게 보기'", card.debugMediaTip == "크게 보기" && !w.panes.cardLarge)
            card.debugPressMedia()
            await wait(0.2)
            check("카드: 그림 자리를 누르면 칸을 채움 (이름 자리와 가장자리는 남김)", w.panes.cardLarge && abs(card.frame.minX - (body.minX + 224)) < 1 && abs(card.frame.minY - (body.minY + 24)) < 1
                  && abs(card.frame.maxX - (body.maxX - 24)) < 1 && abs(card.frame.maxY - (body.maxY - 24)) < 1 && card.debugMediaTip == "작게 보기")
            check("카드: 커진 크기의 그림을 다시 받음", card.debugImageFor == card.frame.size)
            check("카드: 크게 보면 그림이 잘리지 않게 다 보임", !card.debugCovers)
            card.debugPressMedia()
            await wait(0.2)
            check("카드: 다시 누르면 작게", !w.panes.cardLarge && abs(card.frame.width - 288) < 1 && card.debugMediaTip == "크게 보기")
            check("카드: 작게 보면 그림이 자리를 채움", card.debugCovers)
            card.debugPressMedia()
            p.select(rows: [])
            await wait(0.2)
            check("카드: 카드가 사라지면 작게로 돌아감", card.isHidden && !w.panes.cardLarge)
            pick("그림.png", in: p)
            await wait(0.2)
        } else {
            check("카드: 칸이 좁으면 그 칸에는 놓지 않음", card.isHidden)
        }
        pick("표.xlsx", in: p)
        await wait(0.2)
        check("카드: 미리 볼 수 없는 파일이면 없음", card.isHidden)
        pick("사진", in: p)
        await wait(0.2)
        check("카드: 폴더면 없음", card.isHidden)
        if let l = p.tab.listing { p.select(rows: IndexSet(0..<l.count)) }
        await wait(0.2)
        check("카드: 여럿을 고르면 없음", card.isHidden)

        // 두 칸: 지금 칸이 아닌 칸에 뜬다
        await layout(.twoH)
        w.panes.paneDidActivate(p)
        pick("그림.png", in: p)
        await wait(0.3)
        let other = w.panes.panes[1]
        let otherBody = other.view.convert(other.bodyRect, to: w.panes.view)
        check("카드: 두 칸이면 옆 칸의 오른쪽 아래에", !card.isHidden && w.panes.debugCardHost == 1 && abs(card.frame.maxX - (otherBody.maxX - 24)) < 1 && abs(card.frame.maxY - (otherBody.maxY - 24)) < 1)
        w.panes.paneDidActivate(other)
        await wait(0.2)
        check("카드: 지금 칸을 바꾸면 그 칸의 선택을 따름 (고른 것이 없으면 없음)", card.isHidden)
        w.panes.paneDidActivate(p)
        await wait(0.2)
        check("카드: 돌아오면 다시 뜸", !card.isHidden && card.debugName == "그림.png")
        p.go((demo as NSString).appendingPathComponent("문서".decomposedStringWithCanonicalMapping))
        await wait(0.6)
        check("카드: 다른 폴더로 가면 없음", card.isHidden)
        fm.createFile(atPath: (p.tab.path as NSString).appendingPathComponent("메모.txt"), contents: Data("첫 줄\n둘째 줄\n".utf8))
        _ = await until { pick("메모.txt", in: p) }
        await wait(0.3)
        check("카드: 글 파일은 앞부분을 보임", !card.isHidden && card.debugText == "첫 줄\n둘째 줄\n" && !card.hasImage)
        // 동영상·소리: 맥이 재생하는 형식만 카드로 보인다 (종류 규칙은 맥 쪽에서 더한다)
        check("카드: 동영상·소리 형식을 알아봄 (맥이 재생하지 못하는 것은 뺌)",
              CardRule.kind(ext: "MP4") == .video && CardRule.kind(ext: "mov") == .video && CardRule.kind(ext: "mp3") == .audio && CardRule.kind(ext: "wav") == .audio
                  && CardRule.kind(ext: "mkv") == nil && CardRule.kind(ext: "ogg") == nil)
        fm.createFile(atPath: (p.tab.path as NSString).appendingPathComponent("소리.wav"), contents: demoWAV())
        _ = await until { pick("소리.wav", in: p) }
        await wait(0.3)
        check("카드: 소리 파일을 고르면 뜸 (글이 아니라 그림 자리로)", !card.isHidden && card.debugName == "소리.wav" && card.kind == .audio && card.debugText == nil)
        check("썸네일: 동영상·소리는 아이콘 보기에서 종류 아이콘 그대로", p.selectedItems.first.map { !Thumbs.wants($0) } == true)
        // 재생: 단추를 눌러야 시작한다 (사용자 결정). 시험은 소리가 나지 않게 한다
        PreviewCardView.testVolume = 0
        check("카드: 소리 파일에는 재생 단추가 보이고 누르기 전에는 재생하지 않음", card.debugPlayShown && !card.debugHasPlayer)
        card.debugPressPlay()
        check("카드: 재생 단추를 누르면 그 자리에서 재생 (단추는 숨음)", card.debugHasPlayer && !card.debugPlayShown)
        check("카드: 소리가 실제로 재생됨", await until { card.debugPlaying })
        w.panes.updateCard()
        check("카드: 같은 파일을 다시 맞춰도 재생이 이어짐", card.debugHasPlayer)
        _ = await until { pick("메모.txt", in: p) }
        await wait(0.3)
        check("카드: 다른 파일을 고르면 재생을 멈추고, 글 파일에는 재생 단추가 없음", !card.debugHasPlayer && !card.debugPlayShown && card.debugText != nil)
        let made = await makeDemoMOV((p.tab.path as NSString).appendingPathComponent("영상.mov"))
        check("카드 시험 준비: 짧은 동영상 파일을 만듦", made)
        if made {
            _ = await until { pick("영상.mov", in: p) }
            await wait(0.3)
            check("카드: 동영상은 재생 단추와 첫 장면 그림", !card.isHidden && card.kind == .video && card.debugPlayShown)
            check("카드: 동영상의 첫 장면 그림이 그려짐", await until { card.hasImage })
            card.debugPressPlay()
            check("카드: 동영상이 실제로 재생됨", await until { card.debugPlaying })
            card.debugPressMedia()
            await wait(0.2)
            card.debugPressClose()
            await wait(0.2)
            check("카드: 닫으면 재생도 멈춤", card.isHidden && !card.debugHasPlayer)
        }
        PreviewCardView.testVolume = nil
        // UTF-8이 아닌 글: 표식이 있는 UTF-16, 옛 한글(CP949). 이진 파일은 글로 보이지 않는다 (Windows판과 같은 규칙)
        let utf16 = Data([0xFF, 0xFE]) + ("한글 메모".data(using: .utf16LittleEndian) ?? Data())
        let big = Data([0xFE, 0xFF]) + ("한글🙂".data(using: .utf16BigEndian) ?? Data()) + Data([0x61])
        check("카드 글: UTF-16 큰 쪽부터 읽고 끝의 짝 없는 바이트는 버림", CardText.decode(big) == "한글🙂")
        check("카드 글: UTF-16(표식)과 옛 한글(CP949)도 읽음", CardText.decode(utf16) == "한글 메모" && CardText.decode(Data([0xC7, 0xD1, 0xB1, 0xDB, 0x0A, 0x61])) == "한글\na"
              && CardText.decode(Data([0xEF, 0xBB, 0xBF]) + Data("가".utf8)) == "가")
        check("카드 글: 이진 파일은 글이 아님, 잘린 글자는 그 앞까지", CardText.decode(Data([0x50, 0x4B, 0x00, 0x03])) == nil && CardText.decode(Data("가나".utf8).dropLast()) == "가"
              && CardText.decode(Data([0xC7, 0xD1, 0xB1])) == "한")
        check("카드 글: 탭은 칸 넷으로, 앞쪽 줄만", CardText.decode(Data("a\tb".utf8)) == "a    b"
              && CardText.decode(Data(String(repeating: "x\n", count: 200).utf8))?.split(separator: "\n").count == CardText.lines)
        fm.createFile(atPath: (p.tab.path as NSString).appendingPathComponent("old.txt"), contents: Data([0xC7, 0xD1, 0xB1, 0xDB]))
        _ = await until { pick("old.txt", in: p) }
        await wait(0.3)
        check("카드: 옛 한글 글 파일도 글로 보임", !card.isHidden && card.debugText == "한글")
        // 이름 붙은 파이프: 열면 쓰는 쪽을 기다리며 멈춘다. 열지 않고 비워 둔다 (앱이 멈추지 않는다)
        let pipe = (p.tab.path as NSString).appendingPathComponent("pipe.txt")
        check("카드 글: 보통 파일이 아니면 열지 않음", mkfifo(pipe, 0o600) == 0 && CardText.read(pipe, upTo: 4096) == "")
        if await until({ pick("pipe.txt", in: p) }) {
            await wait(0.3)
            check("카드: 파이프를 골라도 멈추지 않고 비워 둠", card.debugText == "")
        }
        try? fm.removeItem(atPath: pipe)
        _ = pick("메모.txt", in: p)
        await wait(0.3)
        p.renameSelection()
        await wait(0.2)
        check("카드: 이름을 고치는 동안 숨김", p.renaming != nil && card.isHidden)
        p.renaming?.end(nil)
        await wait(0.2)
        check("카드: 이름 고치기를 그만두면 다시 뜸", p.renaming == nil && !card.isHidden)
        card.debugPressClose()
        await wait(0.2)
        check("카드: 닫기 단추로 닫음", card.isHidden)
        pick("회의록.md", in: p)
        await wait(0.2)
        check("카드: 다른 파일을 고르면 다시 뜸", !card.isHidden && card.debugName == "회의록.md")
        pick("메모.txt", in: p)
        await wait(0.2)
        check("카드: 닫았던 파일도 다시 고르면 뜸", !card.isHidden && card.debugName == "메모.txt")
        // 훑어보기 판은 맥이 잠겨 있으면 닫히지 않아 열지 않는다: 단추가 그 동작을 부르는지만 본다
        let expand = card.onExpand
        var expanded = 0
        card.onExpand = { expanded += 1 }
        card.debugPressExpand()
        card.onExpand = expand
        check("카드: 훑어보기 단추가 눌림", expanded == 1 && expand != nil)

        // 카드 끄기: 설정 창과 보기 메뉴 (세션의 autopreview. 임시 설정 폴더에 적힌다)
        if let app = NSApp.delegate as? AppDelegate {
            func sessionText() -> String { (try? String(contentsOfFile: configFolder + "/session.txt", encoding: .utf8)) ?? "" }
            let model = SettingsModel(indexAtStartup: false, save: { _ in true }, onChange: { _ in },
                                      places: SearchPlaces(icloud: { false }, setICloud: { _ in true }, folders: { [] }, add: { _ in true }, remove: { _ in true }, pick: { [] }),
                                      onPlaces: {}, side: w.sideDesk)
            app.settings.forget()
            app.settings.show { model }
            let menu = NSApp.mainMenu?.items.first { $0.title == "보기" }?.submenu?.items.first { $0.action == #selector(MainWindowController.toggleCard(_:)) }
            check("카드 설정: 처음에는 켜져 있음 (설정 창, 보기 메뉴)", model.showCard && w.store.side(.card) && menu.map { w.validateMenuItem($0) && $0.state == .on } == true)
            model.showCard = false
            await wait(0.2)
            check("카드 설정: 끄면 바로 사라지고 세션 파일에 적힘", card.isHidden && !w.store.side(.card) && sessionText().contains("autopreview=0"))
            pick("회의록.md", in: p)
            await wait(0.2)
            check("카드 설정: 꺼 두면 다른 파일을 골라도 뜨지 않음", card.isHidden && menu.map { w.validateMenuItem($0) && $0.state == .off } == true)
            let again = MainWindowController(persists: false)
            check("카드 설정: 다시 켜도 꺼진 채", !again.store.side(.card) && !again.panes.cardOn)
            again.window?.close()
            w.toggleCard(nil)
            await wait(0.2)
            check("카드 설정: 보기 메뉴로 켜면 다시 뜨고 설정 창도 따라옴", !card.isHidden && model.showCard && sessionText().contains("autopreview=1"))
            app.settings.forget()
        }

        await layout(before.layout)
        w.panes.paneDidActivate(p)
        p.setStop(before.stop)
        p.go(before.path)
        await wait(0.5)
        try? fm.removeItem(atPath: demo)
    }

    /// 명령 메뉴 ⌘K: 판이 뜨고, 치는 대로 줄이 걸러지고, 키보드로 고르고, 닫힌다
    static func commandChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let item = NSApp.mainMenu?.items.compactMap { $0.submenu?.items.first { $0.action == #selector(MainWindowController.showCommands(_:)) } }.first
        check("명령 메뉴: 보기 메뉴에 ⌘K", item?.title == "명령 메뉴" && item?.keyEquivalent == "k" && item?.keyEquivalentModifierMask == .command)
        check("명령 메뉴: 단축키를 글로", CommandList.keys(item ?? NSMenuItem()) == "⌘K"
              && CommandList.keys(NSMenuItem(title: "", action: nil, keyEquivalent: "\u{8}")) == "⌘⌫")
        let p = w.panes.active
        p.go("/usr")
        await wait(0.3)
        w.showCommands(nil)
        await wait(0.2)
        guard let v = w.commands.view else { return check("명령 메뉴: ⌘K로 판이 뜸", false) }
        check("명령 메뉴: ⌘K로 판이 뜨고 키보드가 입력 칸에", w.commands.isOpen && (w.window?.firstResponder as? NSTextView)?.delegate === v.field)
        check("명령 메뉴: 입력 칸에 설명 글자가 없음", (v.field.placeholderString ?? "").isEmpty && v.field.accessibilityLabel() == "폴더나 명령 찾기")
        let card = v.debugCard
        check("명령 메뉴: 판이 창 가운데 위쪽에", abs(card.midX - v.bounds.midX) < 1 && card.minY >= Tok.spXL && card.minY < v.bounds.height * 0.3 && card.width <= CommandMenuView.width)
        let rows = v.debugRows
        check("명령 메뉴: 치기 전에는 열린 탭부터, 묶음 이름과 함께", rows.first == "# 열린 탭" && rows.contains("# 즐겨찾기") && rows.contains("# 최근 위치"))
        check("명령 메뉴: 첫 줄이 골라져 있음 (묶음 이름은 건너뜀)", v.debugHot?.label == "usr")
        check("명령 메뉴: 최근 위치는 치기 전에 다섯까지", rows.drop { $0 != "# 최근 위치" }.dropFirst().prefix { !$0.hasPrefix("# ") }.count <= CommandList.recentShown)
        let second = rows.filter { !$0.hasPrefix("# ") }.dropFirst().first
        v.debugPress(#selector(NSResponder.moveDown(_:)))
        check("명령 메뉴: ↓로 다음 줄 (묶음 이름은 건너뜀)", second != nil && v.debugHot?.label == second)
        v.debugPress(#selector(NSResponder.moveUp(_:)))
        v.debugPress(#selector(NSResponder.moveUp(_:)))
        check("명령 메뉴: 첫 줄에서 ↑는 마지막 줄로", v.debugHot?.label == v.debugRows.last)
        v.debugPress(#selector(NSResponder.moveDown(_:)))
        check("명령 메뉴: 마지막 줄에서 ↓는 첫 줄로", v.debugHot?.label == "usr")

        let apps = Fmt.displayName("/Applications")
        v.debugType("ㅇㅇ ㅍㄹㄱㄹ")
        check("명령 메뉴: 초성으로 찾음 (응용 프로그램)", apps != "응용 프로그램" || (v.debugRows.contains(apps) && !v.debugRows.contains("usr")))
        v.debugType("APPL")
        check("명령 메뉴: 표시 이름이 달라도 폴더 이름으로 찾음", v.debugRows.contains(apps) && !v.debugRows.contains("usr"))
        // 맞은 글자 굵게: 이름에서 맞은 곳만 (초성이면 그 글자들. 다른 이름으로 맞은 줄과 치기 전에는 없다)
        check("명령 메뉴: 다른 이름(폴더 이름)으로 맞은 줄은 굵게 하지 않음", apps != "응용 프로그램" || v.debugMarks[apps] == "")
        v.debugType("ㅇㅇ ㅍㄹㄱㄹ")
        check("명령 메뉴: 초성으로 맞은 글자도 굵게", apps != "응용 프로그램" || v.debugMarks[apps] == "응용 프로그램")
        v.debugType("US")
        check("명령 메뉴: 맞은 글자를 굵게 (대소문자를 가리지 않음)", v.debugMarks["usr"] == "us")
        v.debugType("")
        check("명령 메뉴: 치기 전에는 굵은 글자가 없음", !v.debugMarks.isEmpty && v.debugMarks.values.allSatisfy(\.isEmpty))
        v.debugType("/usr/lo")
        check("명령 메뉴: 경로처럼 치면 그 경로 줄이 맨 위", v.debugRows.first == "/usr/lo" && v.debugHot?.label == "/usr/lo")
        v.debugType("없는이름zz")
        check("명령 메뉴: 맞는 곳이 없으면 갈 곳 줄이 없음", v.debugRows == ["디스크에서 ‘없는이름zz’ 찾기"])
        v.debugPress(#selector(NSResponder.cancelOperation(_:)))
        await wait(0.2)
        check("명령 메뉴: Esc로 닫히고 키보드가 칸으로", !w.commands.isOpen && (w.window?.firstResponder as? NSView)?.isDescendant(of: p.view) == true)
        w.showCommands(nil)
        w.showCommands(nil)
        check("명령 메뉴: ⌘K를 한 번 더 누르면 닫힘", !w.commands.isOpen)
        w.showCommands(nil)
        w.commands.view?.debugClickOutside()
        check("명령 메뉴: 판 밖을 누르면 닫힘", !w.commands.isOpen)

        // 가기: 줄을 골라 Return (⌥Return 옆 칸, ⌘Return 새 탭)
        func pick(_ typed: String, _ place: CommandOpen = .here, where ok: (CommandItem) -> Bool = { _ in true }) async -> Bool {
            if !w.commands.isOpen { w.showCommands(nil) }
            guard let v = w.commands.view else { return false }
            v.debugType(typed)
            var tries = 0
            while let hot = v.debugHot, !ok(hot), tries < 40 {
                v.debugPress(#selector(NSResponder.moveDown(_:)))
                tries += 1
            }
            guard let hot = v.debugHot, ok(hot) else { w.commands.close(); return false }
            v.debugRun(place)
            await wait(0.4)
            return !w.commands.isOpen
        }
        func isFavorite(_ i: CommandItem) -> Bool { i.group == .favorite }
        let layoutBefore = w.panes.layout
        let tabsBefore = p.tabs.count
        let went = await pick("APPL", where: isFavorite)
        check("명령 메뉴: 즐겨찾기로 감 (Return은 지금 칸의 지금 탭)", went && p.tab.path == "/Applications" && p.tabs.count == tabsBefore)
        let typedPath = await pick("/usr/lib")
        check("명령 메뉴: 친 경로로 감", typedPath && p.tab.path == "/usr/lib")
        let home = await pick("~")
        check("명령 메뉴: ~는 홈", home && p.tab.path == NSHomeDirectory())
        let file = await pick("/usr/bin/true")
        // 큰 폴더라 느린 맥에서는 읽는 데 걸린다: 다 읽은 뒤에 고른다
        for _ in 0..<30 where p.selectedItems.isEmpty { await wait(0.1) }
        check("명령 메뉴: 파일 경로는 그 폴더에서 고름", file && p.tab.path == "/usr/bin" && p.selectedItems.map(\.name) == ["true"])
        let missing = await pick("/없는/곳")
        check("명령 메뉴: 없는 경로는 알림", missing && p.tab.path == "/usr/bin" && p.toast.text.contains("찾을 수 없어요"))
        p.toast.hide()
        var urls: [URL] = []
        w.openURL = { urls.append($0) }
        let share = await pick("smb://nas.local/share")
        check("명령 메뉴: 공유 주소는 맥에 맡김", share && urls.map(\.absoluteString) == ["smb://nas.local/share"])
        let recent = await pick("lib", where: { $0.group == .recent })
        check("명령 메뉴: 최근 위치로 감", recent && p.tab.path == "/usr/lib")

        // 두 칸: 열린 탭으로 가기, 옆 칸에서 열기
        let two = NSMenuItem()
        two.tag = PaneLayout.twoH.rawValue
        w.setLayout(two)
        await wait(0.5)
        let other = await pick("APPL", .other, where: isFavorite)
        check("명령 메뉴: ⌥Return은 옆 칸에서 열고 그 칸으로", other && w.panes.activeIndex == 1 && w.panes.active.tab.path == "/Applications" && p.tab.path == "/usr/lib")
        let tab = await pick("lib", where: { if case .tab = $0.kind { return true } else { return false } })
        check("명령 메뉴: 열린 탭을 고르면 그 칸의 그 탭으로", tab && w.panes.activeIndex == 0 && w.panes.active === p)
        let one = NSMenuItem()
        one.tag = PaneLayout.one.rawValue
        w.setLayout(one)
        await wait(0.5)
        // 한 칸으로 줄이면 접힌 칸은 남아 있어도 가지 않는다: 그 칸의 탭은 줄에 없고, ⌥Return은 보이는 칸의 새 탭
        let hiddenTab = w.commandItems("").contains { if case .tab(let pi, _) = $0.kind { return pi > 0 } else { return false } }
        check("명령 메뉴: 접힌 칸의 탭은 줄에 없음", w.panes.panes.count > 1 && !hiddenTab)
        let folded = p.tabs.count
        let side = await pick("APPL", .other, where: isFavorite)
        check("명령 메뉴: 한 칸이면 ⌥Return은 보이는 칸의 새 탭 (접힌 칸으로 가지 않음)", side && w.panes.activeIndex == 0 && p.tabs.count == folded + 1 && p.tab.path == "/Applications")
        p.closeTab(p.current)
        await wait(0.3)
        let before = p.tabs.count
        let newTab = await pick("APPL", .newTab, where: isFavorite)
        check("명령 메뉴: ⌘Return은 새 탭", newTab && p.tabs.count == before + 1 && p.tab.path == "/Applications")
        p.closeTab(p.current)
        await wait(0.3)

        // 명령: 메뉴 막대에서 모은 것 (이름·단축키 그대로, 지금 쓸 수 없는 것은 없다)
        func isCommand(_ i: CommandItem) -> Bool { i.group == .command }
        p.go("/usr")
        await wait(0.4)
        w.showCommands(nil)
        let listed = w.commandItems("").filter(isCommand)
        let names = listed.map(\.label)
        check("명령: 메뉴 막대의 명령이 이름과 단축키 그대로", listed.first { $0.label == "새 폴더" }?.keys == "⇧⌘N" && listed.first { $0.label == "찾기" }?.keys == "⌘F" && names.contains("설정…"))
        check("명령: 하위 메뉴는 그 이름을 앞에 붙임", names.contains("정렬 기준: 이름") && !names.contains("이름"))
        check("명령: 명령 메뉴 자체와 작업 공간 줄은 뺌", !names.contains("명령 메뉴") && !names.contains("기본") && !listed.contains { $0.label.isEmpty })
        check("명령: 지금 쓸 수 없는 것은 없음 (고른 것이 없으면 복제·휴지통, 뒤로 갈 곳이 없는 앞으로)", !names.contains("복제") && !names.contains("휴지통으로 이동") && !names.contains("앞으로") && names.contains("뒤로"))
        check("명령: 치기 전에는 갈 곳 다음에", w.commands.view?.debugRows.last.map { names.contains($0) } == true && w.commands.view?.debugRows.contains("# 명령") == true)
        w.commands.close()
        let hiddenBefore = w.showHidden
        let ranHidden = await pick("ㅅㄱ ㅍㅇ", where: isCommand)
        check("명령: 초성으로 찾아 실행 (ㅅㄱ ㅍㅇ → 숨김 파일 보기)", ranHidden && w.showHidden != hiddenBefore)
        w.toggleHidden(nil)
        let before2 = w.panes.layout
        let ranLayout = await pick("좌우", where: isCommand)
        check("명령: 표가 달린 명령도 실행 (\(PaneLayout.twoH.name))", ranLayout && w.panes.layout == .twoH)
        let restore = NSMenuItem()
        restore.tag = before2.rawValue
        w.setLayout(restore)
        await wait(0.4)
        let ranUp = await pick("위 폴더", where: isCommand)
        check("명령: 칸이 받는 명령도 실행 (위 폴더)", ranUp && p.tab.path == "/")
        // 최근에 쓴 명령 먼저: 명령 묶음 안에서, 방금 쓴 것부터 (위 폴더 → 화면 나누기 → 숨김 파일 보기)
        let usedFirst = w.commandItems("").filter(isCommand).prefix(3).map(\.label)
        check("명령: 최근에 쓴 명령이 먼저 (방금 쓴 것부터)", w.usedCommands.count == 3 && usedFirst == w.usedCommands
              && usedFirst.first?.contains("위 폴더") == true && usedFirst.dropFirst().first?.contains("좌우") == true)
        let typedOrder = w.commandItems("보기").filter(isCommand).map(\.label)
        check("명령: 글자를 쳐도 맞는 정도가 같으면 최근에 쓴 것이 먼저", typedOrder.first == w.usedCommands.last && typedOrder.count > 1)
        check("명령: 최근 명령은 여덟 개까지, 같은 것은 한 번만", CommandList.note(used: (0..<8).map { "\($0)" }, "3") == ["3", "0", "1", "2", "4", "5", "6", "7"]
              && CommandList.note(used: (0..<8).map { "\($0)" }, "새것").count == 8)
        let disk = await pick("없는이름zz")
        await wait(0.4)
        check("명령: 맞는 것이 없으면 디스크에서 찾기 줄만 남고, 고르면 찾기로 넘김", disk && w.search.isOpen && w.search.box.text == "없는이름zz")
        w.search.close()
        w.showCommands(nil)
        w.commands.view?.debugType("/usr")
        check("명령: 경로를 치면 디스크에서 찾기 줄이 없음", w.commands.view?.debugRows.contains { $0.hasPrefix("디스크에서") } == false)
        w.commands.close()

        // 줄에서 바로 닫기·빼기 (⌘⌫, 고른 줄의 ×): 판은 열린 채로, 묻지 않고
        func hotOn(_ typed: String, where ok: (CommandItem) -> Bool) -> CommandMenuView? {
            if !w.commands.isOpen { w.showCommands(nil) }
            guard let v = w.commands.view else { return nil }
            v.debugType(typed)
            var tries = 0
            while let hot = v.debugHot, !ok(hot), tries < 60 {
                v.debugPress(#selector(NSResponder.moveDown(_:)))
                tries += 1
            }
            return v.debugHot.map(ok) == true ? v : nil
        }
        func isTab(_ i: CommandItem) -> Bool { if case .tab = i.kind { return true } else { return false } }
        p.go("/usr")
        await wait(0.3)
        p.newTab(path: "/usr/lib")
        await wait(0.3)
        let tabCount = p.tabs.count
        if let v = hotOn("lib", where: isTab) {
            check("빼기: 고른 줄에 ×와 이름표 (탭 닫기 ⌘⌫)", v.debugClose.shown && v.debugClose.tip == "탭 닫기  ⌘⌫")
            let closed = v.debugRemove()
            check("빼기: ⌘⌫로 그 탭을 닫고 판은 열린 채, 친 글자 그대로", closed && p.tabs.count == tabCount - 1 && !p.tabs.contains { $0.path == "/usr/lib" }
                  && w.commands.isOpen && v.field.stringValue == "lib" && !v.debugRows.contains("# 열린 탭"))
        } else {
            check("빼기: 열린 탭 줄을 고름", false)
        }
        if tabCount == 2, let v = hotOn("", where: isTab) {
            check("빼기: 칸의 마지막 탭은 닫지 못함 (×가 없고 ⌘⌫는 줄을 치우지 않음)", !v.debugClose.shown && !v.debugRemove() && p.tabs.count == 1)
        }
        if let v = hotOn("lib", where: { $0.group == .recent }), let hot = v.debugHot, case .recent(let gone) = hot.kind {
            let ok = v.debugClose.tip == "최근 위치에서 빼기  ⌘⌫" && v.debugRemove()
            check("빼기: 최근 위치에서 뺌", ok && !w.commandItems("").contains { if case .recent(let r) = $0.kind { return r == gone } else { return false } })
        } else {
            check("빼기: 최근 위치 줄을 고름", false)
        }
        w.togglePins([("/usr/lib", true)])
        if let v = hotOn("lib", where: { $0.group == .pin }) {
            let ok = v.debugClose.tip == "고정 풀기  ⌘⌫" && v.debugRemove()
            check("빼기: 고정한 곳은 고정을 풂", ok && !w.commandItems("").contains { $0.group == .pin && $0.label == "lib" })
        } else {
            check("빼기: 고정한 곳 줄을 고름", false)
        }
        // 즐겨찾기: 뺀 뒤 시험 설정 폴더의 파일을 처음대로 돌려놓는다 (뒤의 시험이 기본 즐겨찾기를 본다)
        let favFile = configFolder + "/favorites.txt"
        let favBefore = FileManager.default.contents(atPath: favFile)
        if let v = hotOn("APPL", where: isFavorite) {
            let ok = v.debugClose.tip == "즐겨찾기에서 빼기  ⌘⌫" && v.debugRemove()
            check("빼기: 즐겨찾기에서 뺌", ok && !w.commandItems("").contains { $0.group == .favorite && $0.alias == "Applications" })
        } else {
            check("빼기: 즐겨찾기 줄을 고름", false)
        }
        w.commands.close()
        if let favBefore { try? favBefore.write(to: URL(fileURLWithPath: favFile)) } else { try? FileManager.default.removeItem(atPath: favFile) }
        try? FileManager.default.removeItem(atPath: configFolder + "/favorites.before-mac-app.txt")
        w.debugSetPins(nil)
        p.toast.hide()

        // 다른 작업 공간으로
        w.debugAddWorkspace()
        let spaces = w.workspaceNames.count, here = w.currentWorkspaceIndex
        let space = await pick("", where: { if case .workspace = $0.kind { return true } else { return false } })
        check("명령 메뉴: 다른 작업 공간으로 바꿈 (지금 공간은 줄에 없음)", space && spaces == 2 && w.currentWorkspaceIndex != here)
        w.switchWorkspace(here)
        w.debugRemoveLastWorkspace()
        let back = NSMenuItem()
        back.tag = layoutBefore.rawValue
        w.setLayout(back)
        await wait(0.3)
    }

    /// 찾기: 정해 준 폴더를 훑고, 치는 대로 결과가 사이드바 자리에 나오고, Return으로 칸에서 열고, 새 파일을 따라가고, Esc로 닫는다
    static func searchChecks(_ w: MainWindowController, check: (String, Bool) -> Void, wait: (Double) async -> Void) async {
        let demo = makeDemoFolder("selftest")
        // 읽을 권한이 없는 폴더 하나 (끝나면 권한을 돌려놓고 지운다)
        let locked = demo + "/잠김"
        try? FileManager.default.createDirectory(atPath: locked, withIntermediateDirectories: true)
        try? FileManager.default.setAttributes([.posixPermissions: 0o000], ofItemAtPath: locked)
        // 하나 더: 맥이 접근을 묻는 폴더가 아닌 것 (파일 권한으로 막힌 폴더는 맥의 설정으로 풀 수 없어 알리지 않는다)
        let blocked = demo + "/막힘"
        try? FileManager.default.createDirectory(atPath: blocked, withIntermediateDirectories: true)
        try? FileManager.default.setAttributes([.posixPermissions: 0o000], ofItemAtPath: blocked)
        defer {
            try? FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: locked)
            try? FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: blocked)
            try? FileManager.default.removeItem(atPath: demo)
        }
        let s = w.search
        s.roots = [demo]
        s.asking = [locked]
        var opened: [URL] = []
        s.openURL = { opened.append($0) }
        w.find(nil)
        await wait(0.3)
        check("⌘F: 결과 자리가 사이드바에 열림", w.sidebar.isShowingSearch && s.box.expanded && s.box.isEditing)
        let wide = w.panes.workbar.debugGeom
        check("작업 막대: 찾기를 펼치면 입력 칸이 240으로 늘고 다른 단추가 왼쪽으로 비켜남",
              wide.search.width == SearchBox.openWidth && abs(s.box.frame.width - SearchBox.openWidth) < 0.5
              && abs(wide.tools.maxX - (wide.search.minX - 8)) < 0.5 && abs(wide.layout.maxX - (wide.tools.minX - 8)) < 0.5)
        check("검색어가 없으면 안내", s.panel.debugHead == "디스크 전체에서 찾기" && s.panel.hits.isEmpty)
        check("Rust 색인이 시험 폴더를 다 훑음", s.index?.settle(ms: 10_000) == true && s.index?.status.ready == true)

        func type(_ t: String) async {
            guard let editor = s.box.field.currentEditor() else { return }
            editor.selectAll(nil)
            editor.insertText(t)
            await wait(0.4)
        }
        func press(_ sel: Selector) async {
            (s.box.field.currentEditor() as? NSTextView)?.doCommand(by: sel)
            await wait(0.6)
        }

        await type("보고 2026")
        check("찾는 곳이 머리 줄 바로 아래에 있음", s.panel.debugScopeUnderHead)
        check("찾는 곳 글자가 잘리지 않음", s.panel.debugScopeFits)
        check("읽지 못한 폴더는 맥이 접근을 묻는 것만 아래 줄에 알림", s.index?.denied == [locked] && s.panel.debugDenied == "‘잠김’ 폴더를 읽지 못했어요" && s.panel.debugDeniedFits)
        check("여럿이면 첫 이름과 수", SearchPanel.deniedText(["/a/문서", "/a/사진", "/b"]) == "‘문서’ 등 3곳을 읽지 못했어요" && SearchPanel.deniedText([]).isEmpty)
        s.panel.debugPressDenied()
        check("알림을 누르면 맥 설정의 '파일 및 폴더'를 엶", opened == [SearchController.privacyURL])
        check("치는 대로 찾음 (나뉜 꼴로 저장된 한글)", s.panel.debugNames == ["2026 주간보고.xlsx"] && s.panel.debugHead == "결과 1개")
        let marks = SearchIndex.marks(query: "보고 2026", name: "2026 주간보고.xlsx")
        check("맞은 곳을 굵게 (2026, 보고)", marks == [NSRange(location: 0, length: 4), NSRange(location: 7, length: 2)])

        await press(#selector(NSResponder.insertNewline(_:)))
        let p = w.panes.active
        /// 폴더를 읽고 파일을 고르는 데 걸리는 시간이 그때그때 달라, 될 때까지 (길어도 3초) 기다린다
        func until(_ ok: () -> Bool) async -> Bool {
            for _ in 0..<30 {
                if ok() { return true }
                await wait(0.1)
            }
            return ok()
        }
        check("Return: 그 파일의 폴더를 열고 파일을 고름", await until { p.tab.path == demo + "/문서" && p.selectedItems.map(\.name) == ["2026 주간보고.xlsx"] })
        check("키보드는 입력 칸에 남음", s.box.isEditing)

        await type("2026")
        check("여러 결과", s.panel.hits.count == 2)
        await press(#selector(NSResponder.moveDown(_:)))
        check("↓로 다음 결과", s.hot == 1)
        check("손쉬운 사용: 표의 선택이 고른 결과를 따라감", s.panel.debugSelectedRow == 1)

        await type("제주")
        await press(#selector(NSResponder.insertNewline(_:)))
        check("폴더는 칸에서 들어감", p.tab.path == demo + "/사진/제주")

        FileManager.default.createFile(atPath: demo + "/업무/새 계약서.pdf", contents: Data("x".utf8))
        await type("계약서")
        var followed = false
        for _ in 0..<30 where !followed {
            await wait(0.2)
            followed = s.panel.debugNames.contains("새 계약서.pdf")
        }
        check("새 파일이 결과에 따라 들어옴 (FSEvents)", followed && s.panel.hits.count == 2)

        await type("없는이름zz")
        check("맞는 것이 없으면 그렇다고", s.panel.hits.isEmpty && s.panel.debugHead == "결과 0개")

        // 결과에서 바로 하는 일: 우클릭 메뉴와 끌기 (휴지통은 시험용 가짜 휴지통, 클립보드는 따로 둔 것)
        let junk = demo + "/업무/버릴것.txt"
        FileManager.default.createFile(atPath: junk, contents: Data("x".utf8))
        await type("버릴것")
        for _ in 0..<30 where s.panel.debugNames != ["버릴것.txt"] { await wait(0.2) }
        let rowMenu = s.menu(row: 0)
        func pressMenu(_ title: String) {
            guard let i = rowMenu?.items.first(where: { $0.title == title }), let action = i.action else { return }
            NSApp.sendAction(action, to: i.target, from: i)
        }
        check("결과 우클릭: 메뉴 (휴지통은 맨 끝)", rowMenu?.items.filter { !$0.isSeparatorItem }.map(\.title) == ["열기", "폴더에서 보기", "새 탭에서 열기", "복사", "경로 복사", "휴지통으로 이동"])
        pressMenu("경로 복사")
        check("결과 우클릭: 경로 복사", FileClipboard.board.string(forType: .string) == junk)
        pressMenu("복사")
        check("결과 우클릭: 복사 (파일을 클립보드에)", FileClipboard.read() == [junk])
        // 결과의 복사 키: ⌘C는 입력 칸에 고른 글자가 없을 때 고른 결과를 파일로, ⌥⌘C는 고른 결과의 경로를
        FileClipboard.writeText("비움")
        check("결과 키: 입력 칸에 고른 글자가 있으면 ⌘C는 글자 복사로 넘김", !s.box.copyKey(textPicked: true) && FileClipboard.read().isEmpty)
        check("결과 키: 고른 글자가 없으면 ⌘C가 고른 결과를 파일로 담음", s.box.copyKey(textPicked: false) && FileClipboard.read() == [junk])
        FileClipboard.writeText("비움")
        check("결과 키: 준비 (키보드가 찾기 입력 칸에)", s.box.isEditing)
        w.copyPaths(nil)
        check("결과 키: ⌥⌘C가 고른 결과의 경로를 담음 (칸의 것이 아니라)", FileClipboard.board.string(forType: .string) == junk && p.toast.text == "경로를 복사했어요: \(junk)")
        let tabsBefore = p.tabs.count
        pressMenu("새 탭에서 열기")
        await wait(0.6)
        check("결과 우클릭: 새 탭에서 그 폴더를 열고 파일을 고름", p.tabs.count == tabsBefore + 1 && p.tab.path == demo + "/업무" && p.selectedItems.map(\.name) == ["버릴것.txt"])
        p.closeTab()
        // 새 탭이 키보드를 칸으로 가져갔다: 입력 칸으로 돌아온다 (결과는 그대로 남아 있다)
        w.find(nil)
        await wait(0.3)
        check("결과 우클릭 뒤에도 결과가 남음", s.panel.debugNames == ["버릴것.txt"] && s.box.isEditing)
        check("미리 보기 창: 찾기 입력 칸에 키보드가 있으면 고른 결과를 봄", s.previewHit?.name == "버릴것.txt")
        w.panes.active.focus()
        check("미리 보기 창: 칸으로 돌아가면 찾기 결과를 보지 않음 (Windows pal_focus와 같다)", s.previewHit == nil && !s.box.isEditing)
        w.window?.makeFirstResponder(s.box.field)
        check("미리 보기 창: 다시 찾기 입력 칸으로 오면 결과를 봄", s.box.isEditing && s.previewHit != nil)
        check("결과 줄을 끌면 그 파일이 실림", s.panel.debugDragURL(0)?.path == junk && s.panel.debugDragURL(9) == nil)
        _ = p.performDrop(paths: [junk], copyOnly: true, to: demo + "/문서")
        for _ in 0..<30 where !FileManager.default.fileExists(atPath: demo + "/문서/버릴것.txt") { await wait(0.2) }
        check("끌어다 폴더에 놓으면 복사됨", FileManager.default.fileExists(atPath: demo + "/문서/버릴것.txt") && FileManager.default.fileExists(atPath: junk))
        for _ in 0..<30 where s.panel.hits.count != 2 { await wait(0.2) }
        let junkRow = s.panel.hits.firstIndex { $0.path == junk } ?? 0
        _ = s.menu(row: junkRow)
        pressMenu("휴지통으로 이동")
        for _ in 0..<30 where FileManager.default.fileExists(atPath: junk) || s.panel.hits.count != 1 { await wait(0.2) }
        check("결과 우클릭: 휴지통으로 이동", !FileManager.default.fileExists(atPath: junk))
        check("결과 우클릭: 휴지통으로 보낸 것은 결과에서도 빠짐", s.panel.hits.map(\.path) == [demo + "/문서/버릴것.txt"])
        try? FileManager.default.removeItem(atPath: demo + "/문서/버릴것.txt")
        await type("제주")
        check("결과 우클릭: 폴더는 '폴더에서 보기'가 없음", s.menu(row: 0)?.items.filter { !$0.isSeparatorItem }.map(\.title) == ["열기", "새 탭에서 열기", "복사", "경로 복사", "휴지통으로 이동"])

        // 결과 줄의 크기·수정한 날짜 (줄이 보일 때 디스크에서 읽는다)
        try? Data(count: 2048).write(to: URL(fileURLWithPath: demo + "/업무/견적서 2026.pdf"))
        try? FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSinceNow: -3 * 24 * 3600)], ofItemAtPath: demo + "/업무/견적서 2026.pdf")
        await type("견적서")
        for _ in 0..<30 where s.panel.debugMeta(0)?.first?.isEmpty != false { await wait(0.1) }
        check("결과 줄: 파일은 크기와 수정한 날짜가 보임", s.panel.debugNames == ["견적서 2026.pdf"]
              && s.panel.debugMeta(0) == [Fmt.bytes(2048), Fmt.date(Date(timeIntervalSinceNow: -3 * 24 * 3600))])
        await type("제주")
        for _ in 0..<30 where s.panel.debugMeta(0)?.last?.isEmpty != false { await wait(0.1) }
        check("결과 줄: 폴더는 날짜만 (크기는 비움)", s.panel.debugMeta(0)?.first == "" && s.panel.debugMeta(0)?.last?.isEmpty == false)
        // 앱 같은 패키지는 색인에서 파일로 오지만 디스크에서는 폴더다: 폴더 자체의 크기를 보이지 않는다
        let pack = SearchMeta.read(SearchHit(path: NSTemporaryDirectory(), name: "가짜.app", isDir: false))
        check("결과 줄: 속이 폴더인 것(앱)은 크기를 비움", pack.size == nil && pack.modified != nil)
        check("사이드바: 기본 즐겨찾기의 그림이 저장한 즐겨찾기와 같음 (하나를 넣어도 바뀌지 않게)",
              SidebarViewController.defaultFavorites().allSatisfy { $0.art == SidebarViewController.art(for: $0.path, isDir: true) })
        let noon = Calendar.current.date(bySettingHour: 12, minute: 0, second: 0, of: Date()) ?? Date()
        check("결과 줄의 날짜 꼴: 오늘은 시각만, 어제는 '어제'", Fmt.shortDate(noon, now: noon) == "오후 12:00" && Fmt.shortDate(noon.addingTimeInterval(-24 * 3600), now: noon) == "어제"
              && Fmt.shortDate(nil) == "" && Fmt.shortDate(noon.addingTimeInterval(-400 * 24 * 3600), now: noon) == Fmt.date(noon.addingTimeInterval(-400 * 24 * 3600), now: noon))

        // 여럿 고르기: ⌘·⇧+누르기, ⇧↑·⇧↓. 고르기만 하고 그 폴더로 가지 않는다
        for n in ["가", "나", "다", "라"] { FileManager.default.createFile(atPath: demo + "/업무/모음 \(n).txt", contents: Data("x".utf8)) }
        FileManager.default.createFile(atPath: demo + "/문서/모음 마.txt", contents: Data("x".utf8))
        await type("모음")
        for _ in 0..<40 where s.panel.hits.count != 5 { await wait(0.2) }
        let rowOf = { (n: String) in s.panel.hits.firstIndex { $0.name.precomposedStringWithCanonicalMapping == "모음 \(n).txt" } ?? -1 }
        p.go(demo)
        await wait(0.4)
        w.find(nil)
        await wait(0.3)
        s.panel.onClick?(0, false)
        await wait(0.5)
        let wentTo = p.tab.path
        check("여럿 고르기: 그냥 누르면 하나만 고르고 그 폴더로 감", s.panel.debugPickedRows == [0] && wentTo == s.panel.hits[0].parent)
        s.panel.onPick?(2, false)
        check("여럿 고르기: ⌘+누르면 넣음 (폴더는 그대로)", s.panel.debugPickedRows == [0, 2] && s.picked == [0, 2] && p.tab.path == wentTo)
        s.panel.onPick?(2, false)
        check("여럿 고르기: ⌘+다시 누르면 뺌", s.panel.debugPickedRows == [0] && s.hot == 0)
        s.panel.onPick?(0, false)
        check("여럿 고르기: 마지막 하나는 빼지 않음", s.panel.debugPickedRows == [0])
        s.panel.onPick?(3, true)
        check("여럿 고르기: ⇧+누르면 거기까지", s.panel.debugPickedRows == [0, 1, 2, 3] && s.hot == 3)
        await press(#selector(NSResponder.moveUp(_:)))
        check("여럿 고르기: ↑·↓는 다시 하나만", s.panel.debugPickedRows == [2])
        await press(#selector(NSResponder.moveDownAndModifySelection(_:)))
        await press(#selector(NSResponder.moveDownAndModifySelection(_:)))
        check("여럿 고르기: ⇧↓로 넓힘", s.panel.debugPickedRows == [2, 3, 4])
        await press(#selector(NSResponder.moveUpAndModifySelection(_:)))
        check("여럿 고르기: ⇧↑로 되돌아오면 줄어듦", s.panel.debugPickedRows == [2, 3] && s.hot == 3)

        // 고른 것 모두에 하는 일: 우클릭 메뉴, 끌기, Return
        func titles(_ m: NSMenu?) -> [String] { m?.items.filter { !$0.isSeparatorItem }.map(\.title) ?? [] }
        func pressIn(_ m: NSMenu?, _ title: String) {
            guard let i = m?.items.first(where: { $0.title == title }), let action = i.action else { return }
            NSApp.sendAction(action, to: i.target, from: i)
        }
        let manyMenu = s.menu(row: 2)
        check("여럿: 고른 것 가운데 하나를 우클릭하면 고른 것은 그대로, '폴더에서 보기'는 없음", s.panel.debugPickedRows == [2, 3] && titles(manyMenu) == ["열기", "새 탭에서 열기", "복사", "경로 복사", "휴지통으로 이동"])
        let two = [s.panel.hits[2].path, s.panel.hits[3].path]
        pressIn(manyMenu, "경로 복사")
        check("여럿: 경로 복사는 한 줄에 하나", FileClipboard.board.string(forType: .string) == two.joined(separator: "\n") && p.toast.text == "경로 2개를 복사했어요")
        pressIn(manyMenu, "복사")
        check("여럿: 복사는 모두 클립보드에", FileClipboard.read() == two)
        check("여럿: 고른 것 가운데 하나를 끌면 모두, 다른 줄을 끌면 그 하나", s.panel.debugDragURLs(3).map(\.path) == two && s.panel.debugDragURLs(0).map(\.path) == [s.panel.hits[0].path])
        let keepFiles = PaneViewController.openFiles, keepAsk = PaneViewController.confirmOpenMany
        var files: [URL] = []
        var asked: [Int] = []
        PaneViewController.openFiles = { files += $0 }
        PaneViewController.confirmOpenMany = { asked.append($0); return false }
        await press(#selector(NSResponder.insertNewline(_:)))
        check("여럿: Return은 고른 것을 모두 엶 (15개까지는 묻지 않음)", files.map(\.path) == two && asked.isEmpty)
        PaneViewController.openFiles = keepFiles
        PaneViewController.confirmOpenMany = keepAsk
        check("여럿: 다른 줄을 우클릭하면 그 줄만 고름", titles(s.menu(row: 0)).contains("폴더에서 보기") && s.panel.debugPickedRows == [0])
        // 휴지통: 폴더가 달라도 한꺼번에 (시험용 가짜 휴지통)
        let ma = rowOf("마"), ga = rowOf("가")
        s.panel.onClick?(ga, false)
        s.panel.onPick?(ma, false)
        let gone = [s.panel.hits[ga].path, s.panel.hits[ma].path]
        pressIn(s.menu(row: ma), "휴지통으로 이동")
        for _ in 0..<40 where gone.contains(where: FileManager.default.fileExists(atPath:)) || s.panel.hits.count != 3 { await wait(0.2) }
        check("여럿: 휴지통으로 이동 (서로 다른 폴더의 것도)", !gone.contains(where: FileManager.default.fileExists(atPath:)) && s.panel.hits.count == 3)
        check("여럿: 결과가 바뀌면 남은 줄 하나만 고름", s.panel.debugPickedRows.count == 1)
        for n in ["나", "다", "라"] { try? FileManager.default.removeItem(atPath: demo + "/업무/모음 \(n).txt") }
        try? FileManager.default.removeItem(atPath: (NSTemporaryDirectory() as NSString).appendingPathComponent("sakadu-fake-trash-\(getpid())"))
        p.go(demo)
        await wait(0.4)
        w.find(nil)
        await wait(0.3)

        // 종류·수정한 날짜로 거르기 (머리 줄의 거르기 단추. 규칙과 이름은 공용 코드)
        await type("제주 | 2026")
        check("거르기 전: 폴더 하나와 문서 둘", s.panel.hits.count == 3 && !s.panel.debugFilterOn && s.panel.debugFilterTip == "거르기")
        let fmenu = s.panel.filterMenu()
        check("거르기 메뉴: 종류와 수정한 날짜, 지금 것에 체크", fmenu.items.filter { $0.action != nil }.map(\.title) == ["모든 종류", "폴더", "그림", "동영상", "소리", "문서", "압축 파일", "언제든", "하루 안", "7일 안", "30일 안", "1년 안"]
              && fmenu.items.filter { $0.state == .on }.map(\.title) == ["모든 종류", "언제든"])
        func pickFilter(_ title: String) async {
            let m = s.panel.filterMenu()
            guard let i = m.items.first(where: { $0.title == title }), let action = i.action else { return }
            NSApp.sendAction(action, to: i.target, from: i)
            await wait(0.4)
        }
        await pickFilter("폴더")
        check("거르기: 폴더만", s.panel.debugNames == ["제주"] && s.panel.debugHead == "결과 1개" && s.panel.debugFilterOn && s.panel.debugFilterTip == "거르기: 폴더")
        await pickFilter("문서")
        check("거르기: 문서만", Set(s.panel.debugNames) == ["2026 주간보고.xlsx", "견적서 2026.pdf"] && s.panel.filterMenu().items.filter { $0.state == .on }.map(\.title) == ["문서", "언제든"])
        // 한 파일을 40일 전에 고친 것으로 둔다
        try? FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSinceNow: -40 * 24 * 3600)], ofItemAtPath: demo + "/업무/견적서 2026.pdf")
        await pickFilter("30일 안")
        check("거르기: 종류와 날짜를 함께 (40일 전 것은 빠짐)", s.panel.debugNames == ["2026 주간보고.xlsx"] && s.panel.debugFilterTip == "거르기: 문서 · 30일 안")
        await pickFilter("1년 안")
        check("거르기: 1년 안이면 다시 나옴", s.panel.hits.count == 2)
        await pickFilter("동영상")
        check("거르기: 맞는 것이 없으면 무엇으로 거르는지 알림", s.panel.hits.isEmpty && s.panel.debugHelp.contains("‘동영상 · 1년 안’로 걸러 보고 있어요"))
        await pickFilter("모든 종류")
        await pickFilter("언제든")
        check("거르기를 풀면 처음대로", s.panel.hits.count == 3 && !s.panel.debugFilterOn && s.filter.isNone)
        await pickFilter("그림")
        s.close()
        await wait(0.3)
        w.find(nil)
        await wait(0.3)
        check("찾기를 닫으면 거르기도 풀림", s.filter.isNone && !s.panel.debugFilterOn && s.box.isEditing)

        // 지금 폴더로 좁히기 (⌥⌘F, 머리 줄의 찾는 곳)
        let hereItem = NSApp.mainMenu?.items.compactMap { $0.submenu?.items.first { $0.action == #selector(MainWindowController.findHere(_:)) } }.first
        check("메뉴: 지금 폴더에서 찾기 ⌥⌘F", hereItem?.keyEquivalent == "f" && hereItem?.keyEquivalentModifierMask == [.command, .option])
        let whole = s.panel.scope
        p.go(demo + "/업무")
        await wait(0.4)
        await type("2026")
        check("좁히기 전: 전체에서 찾음", s.panel.hits.count == 2 && !s.narrowed)
        w.findHere(nil)
        await wait(0.4)
        check("⌥⌘F: 지금 폴더 아래 것만", s.narrowed && s.panel.debugNames == ["견적서 2026.pdf"] && s.panel.debugHead == "결과 1개")
        check("좁히면 찾는 곳이 지금 폴더로 보이고 메뉴에 체크", s.panel.scope == "찾는 곳: 업무" && hereItem.map { w.validateMenuItem($0) && $0.state == .on } == true)
        p.go(demo + "/문서")
        await wait(0.5)
        check("폴더를 옮기면 결과가 따라감", s.panel.debugNames == ["2026 주간보고.xlsx"] && s.panel.scope == "찾는 곳: 문서")
        p.go(demo)
        await wait(0.5)
        check("아래 폴더까지 찾음", s.panel.hits.count == 2)
        p.go("/usr")
        await wait(0.5)
        check("찾는 곳 밖의 폴더면 그렇다고 알림", s.panel.hits.isEmpty && s.panel.debugNote == SearchController.outsideText("/usr") && s.panel.debugHead == "이 폴더에서 찾기")
        s.panel.debugPressScope()
        await wait(0.4)
        check("찾는 곳을 누르면 전체로", !s.narrowed && s.panel.hits.count == 2 && s.panel.scope == whole && s.panel.debugNote == nil)
        s.panel.debugPressScope()
        await wait(0.4)
        check("한 번 더 누르면 다시 지금 폴더로", s.narrowed && s.panel.debugNote != nil)
        p.go(demo + "/업무")
        await wait(0.5)
        check("찾는 곳 안으로 돌아오면 다시 찾음", s.panel.debugNames == ["견적서 2026.pdf"])
        w.findHere(nil)
        await wait(0.4)
        check("⌥⌘F 한 번 더: 전체로", !s.narrowed && s.panel.hits.count == 2 && hereItem.map { w.validateMenuItem($0) && $0.state == .off } == true)

        await press(#selector(NSResponder.cancelOperation(_:)))
        check("Esc: 글자를 지우고 안내로", s.box.text.isEmpty && s.isOpen && s.panel.debugHead == "디스크 전체에서 찾기")
        await press(#selector(NSResponder.cancelOperation(_:)))
        check("Esc 한 번 더: 닫힘", !s.isOpen && !w.sidebar.isShowingSearch && !s.box.expanded)
        check("닫으면 키보드가 칸으로", (w.window?.firstResponder as? NSView)?.isDescendant(of: p.view) == true)
        await wait(0.3)
        check("작업 막대: 닫으면 돋보기 단추로 접힘", w.panes.workbar.debugGeom.search.width == Tok.toolW && abs(s.box.frame.width - Tok.toolW) < 0.5)
        w.find(nil)
        await wait(0.3)
        s.box.field.stringValue = "견적"
        s.box.debugPressClose()
        check("작업 막대: 입력 칸의 닫기 단추를 누르면 찾기가 닫힘", !s.isOpen && !w.sidebar.isShowingSearch && !s.box.expanded && s.box.text.isEmpty)
        // 설정에서 찾을 곳을 바꾸면 바로 다시 모은다 (임시 설정 폴더의 search.txt에만 쓴다)
        let extra = makeDemoFolder("selftest-extra")
        defer { try? FileManager.default.removeItem(atPath: extra) }
        w.find(nil)
        await wait(0.3)
        // 이 폴더도 찾기: 지금 칸의 폴더가 찾는 곳 밖이고 맞는 것이 없으면 권한다 (임시 설정 폴더의 search.txt에만 쓴다)
        let offerTitle = "‘\(Fmt.displayName(extra))’ 폴더도 찾기"
        check("이 폴더도 찾기: 찾는 곳 안의 폴더에서는 없음", { p.go(demo); return true }())
        await wait(0.5)
        await type("없는이름zz")
        check("이 폴더도 찾기: 지금 폴더가 찾는 곳 안이면 권하지 않음", s.panel.hits.isEmpty && s.panel.debugOffer == nil)
        p.go(extra)
        await wait(0.5)
        check("이 폴더도 찾기: 찾는 곳 밖의 폴더에서 맞는 것이 없으면 권함", s.panel.debugOffer == offerTitle)
        await type("바다")
        check("이 폴더도 찾기: 결과가 있으면 권하지 않음", s.panel.debugNames == ["바다.jpg"] && s.panel.debugOffer == nil)
        w.findHere(nil)
        await wait(0.4)
        check("이 폴더도 찾기: 좁힌 폴더가 찾는 곳 밖일 때도 권함", s.panel.debugNote == SearchController.outsideText(extra) && s.panel.debugOffer == offerTitle)
        let old = s.index
        s.panel.debugPressOffer()
        check("이 폴더도 찾기: 누르면 찾을 곳에 더하고 새로 모음", SearchIndex.folders == [extra] && s.index != nil && s.index !== old && s.index?.settle(ms: 10_000) == true
              && p.toast.text == "‘\(Fmt.displayName(extra))’ 폴더를 찾을 곳에 더했어요")
        for _ in 0..<30 where s.panel.hits.count != 1 { await wait(0.2) }
        check("이 폴더도 찾기: 더한 폴더에서 좁혀 찾음 (단추는 사라짐)", s.panel.hits.map(\.path) == [extra + "/사진/제주/바다.jpg"] && s.panel.debugOffer == nil && s.panel.debugNote == nil)
        // 되돌린다 (뒤의 시험이 더하기 전부터 본다)
        w.findHere(nil)
        _ = SearchIndex.removeFolder(extra)
        s.placesChanged()
        _ = s.index?.settle(ms: 10_000)
        p.go(demo + "/업무")
        await wait(0.5)
        await type("바다")
        check("더하기 전: 시험 폴더의 것만", s.panel.debugNames == ["바다.jpg"])
        let before = s.index
        check("찾을 곳에 폴더 더하기 (설정 파일)", SearchIndex.addFolder(extra) && SearchIndex.folders == [extra])
        s.placesChanged()
        check("찾을 곳이 바뀌면 이름을 새로 모음", s.index != nil && s.index !== before && s.index?.roots == [demo, extra] && s.index?.settle(ms: 10_000) == true)
        await wait(0.6)
        check("더한 폴더의 것도 찾고, 찾는 곳에도 보임", s.panel.hits.count == 2 && s.panel.scope.contains(Fmt.displayName(extra)))
        check("빼기 (설정 파일)", SearchIndex.removeFolder(extra) && SearchIndex.folders.isEmpty)
        s.placesChanged()
        _ = s.index?.settle(ms: 10_000)
        await wait(0.6)
        check("뺀 폴더의 것은 더 찾지 않음", s.panel.debugNames == ["바다.jpg"] && s.index?.roots == [demo])
        s.close()
        await wait(0.2)

        w.findHere(nil)
        await wait(0.3)
        let openedNarrow = s.isOpen && s.narrowed && s.panel.debugHead == "이 폴더에서 찾기"
        s.close()
        check("닫힌 채 ⌥⌘F: 좁힌 채로 열리고, 닫으면 좁히기가 풀림", openedNarrow && !s.isOpen && !s.narrowed)
    }
}
