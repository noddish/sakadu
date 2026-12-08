import AppKit
import Quartz

/// 앱 시작과 메뉴 막대. 메뉴 동작은 대상 없이(응답 사슬) 보내 메인 창(MainWindowController)이 받는다.
/// 단축키는 Finder 관례와 시안(app.js)의 키 지도를 따른다.
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var main: MainWindowController?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let w = MainWindowController()
        main = w
        NSApp.mainMenu = buildMenu(workspaces: w.workspaceNames)
        w.showWindow(nil)
        NSApp.activate()
        Snapshot.runIfAsked(window: w)
        SelfTest.runIfAsked(window: w)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    // ── 메뉴 막대 ──

    private func buildMenu(workspaces: [(String, String)]) -> NSMenu {
        let bar = NSMenu()

        let app = submenu(bar, "사카두")
        app.addItem(withTitle: "사카두에 관하여", action: #selector(showAbout(_:)), keyEquivalent: "").target = self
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
        add(file, "열기", #selector(MainWindowController.openSelection(_:)), "o")
        add(file, "훑어보기", #selector(MainWindowController.quickLook(_:)), "y")
        file.addItem(.separator())
        add(file, "탭 닫기", #selector(MainWindowController.closeTabOrWindow(_:)), "w")

        let edit = submenu(bar, "편집")
        add(edit, "실행 취소", Selector(("undo:")), "z")
        add(edit, "실행 복귀", Selector(("redo:")), "z", [.command, .shift])
        edit.addItem(.separator())
        add(edit, "오려두기", #selector(NSText.cut(_:)), "x")
        add(edit, "복사하기", #selector(NSText.copy(_:)), "c")
        add(edit, "붙여넣기", #selector(NSText.paste(_:)), "v")
        add(edit, "전체 선택", #selector(NSText.selectAll(_:)), "a")
        edit.addItem(.separator())
        add(edit, "찾기", #selector(MainWindowController.find(_:)), "f")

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
        for l in PaneLayout.allCases {
            add(view, l.name, #selector(MainWindowController.setLayout(_:)), "\(l.rawValue)", [.command, .option], tag: l.rawValue)
        }
        view.addItem(.separator())
        add(view, "숨김 파일 보기", #selector(MainWindowController.toggleHidden(_:)), ".", [.command, .shift])
        add(view, "사이드바 보기", #selector(NSSplitViewController.toggleSidebar(_:)), "s", [.command, .control])
        add(view, "다시 읽기", #selector(MainWindowController.reloadFolder(_:)), "r")

        let go = submenu(bar, "이동")
        add(go, "뒤로", #selector(MainWindowController.goBack(_:)), "[")
        add(go, "앞으로", #selector(MainWindowController.goForward(_:)), "]")
        let up = add(go, "위 폴더", #selector(MainWindowController.goUp(_:)), String(UnicodeScalar(NSUpArrowFunctionKey)!))
        up.keyEquivalentModifierMask = .command
        go.addItem(.separator())
        add(go, "홈", #selector(MainWindowController.goPlace(_:)), "h", [.command, .shift], tag: 0)
        add(go, "데스크탑", #selector(MainWindowController.goPlace(_:)), "d", [.command, .shift], tag: 1)
        add(go, "다운로드", #selector(MainWindowController.goPlace(_:)), "l", [.command, .option], tag: 2)
        add(go, "응용 프로그램", #selector(MainWindowController.goPlace(_:)), "a", [.command, .shift], tag: 3)
        add(go, "문서", #selector(MainWindowController.goPlace(_:)), "o", [.command, .shift], tag: 4)

        let ws = submenu(bar, "작업 공간")
        let names = workspaces.isEmpty ? [("기본", "")] : workspaces
        for (i, w) in names.enumerated() {
            let item = add(ws, w.0, #selector(MainWindowController.pickWorkspace(_:)), i < 9 ? "\(i + 1)" : "", [.control], tag: i)
            item.image = WorkspaceSwitch.tile(color: Pal.workspace(w.1), side: 16)
        }

        let window = submenu(bar, "윈도우")
        window.addItem(withTitle: "최소화", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        window.addItem(withTitle: "확대/축소", action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        NSApp.windowsMenu = window

        let help = submenu(bar, "도움말")
        NSApp.helpMenu = help
        return bar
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

    @objc private func showAbout(_ sender: Any?) {
        NSApp.orderFrontStandardAboutPanel(options: [
            .applicationName: "사카두",
            .applicationVersion: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? Core.version,
            .version: "Rust 공용 코드 \(Core.version)",
        ])
    }
}

/// 확인용 그림: `--snapshot <PNG> [--stop <0-5>] [--layout <1-5>]`이면 창을 그려 PNG로 남기고 끝낸다 (화면 녹화 권한 없이 창만 그린다).
/// 유리 효과(사이드바 바탕)는 실제 화면과 조금 다를 수 있다
enum Snapshot {
    static func runIfAsked(window w: MainWindowController) {
        let args = CommandLine.arguments
        func value(_ name: String) -> String? { args.firstIndex(of: name).flatMap { args.indices.contains($0 + 1) ? args[$0 + 1] : nil } }
        guard let out = value("--snapshot") else { return }
        if let l = value("--layout").flatMap(Int.init).flatMap(PaneLayout.init(rawValue:)) {
            let item = NSMenuItem()
            item.tag = l.rawValue
            w.setLayout(item)
        }
        if let s = value("--stop").flatMap(Int.init).flatMap(ViewStop.init(rawValue:)) { w.panes.active.setStop(s) }
        if args.contains("--dark") { NSApp.appearance = NSAppearance(named: .darkAqua) }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
            if args.contains("--select") { w.panes.active.selectFirstRows(3) }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                guard let win = w.window, let frame = win.contentView?.superview else { exit(1) }
                for p in w.panes.panes { FileHandle.standardError.write("칸 \(p.debugColumns)\n".data(using: .utf8)!) }
                for x in NSApp.windows { FileHandle.standardError.write("창 \(x.className) \(x.frame) 보임=\(x.isVisible)\n".data(using: .utf8)!) }
                frame.layoutSubtreeIfNeeded()
                guard let rep = frame.bitmapImageRepForCachingDisplay(in: frame.bounds) else { exit(1) }
                frame.cacheDisplay(in: frame.bounds, to: rep)
                try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: out))
                exit(0)
            }
        }
    }
}

/// 확인용 동작 시험: `--selftest`면 실제 창에서 이동·탭·정렬·훑어보기를 해 보고 결과를 찍은 뒤 끝낸다 (실패가 있으면 1로 끝난다)
enum SelfTest {
    static func runIfAsked(window w: MainWindowController) {
        guard CommandLine.arguments.contains("--selftest") else { return }
        Task { @MainActor in
            var failed = 0
            func check(_ name: String, _ ok: Bool) {
                print("\(ok ? "통과" : "실패")  \(name)")
                if !ok { failed += 1 }
            }
            func wait(_ s: Double = 0.6) async { try? await Task.sleep(for: .seconds(s)) }
            let p = w.panes.active
            await wait()
            let home = NSHomeDirectory()
            check("처음 폴더는 홈", p.tab.path == home)
            check("홈을 Rust로 읽음", (p.tab.listing?.count ?? 0) > 0)

            p.go("/Applications")
            await wait()
            check("응용 프로그램으로 이동", p.tab.path == "/Applications" && (p.tab.listing?.count ?? 0) > 0)
            check("창 제목이 따라감", w.window?.title == Fmt.displayName("/Applications"))
            check("앱은 파일로 다룸 (.app)", p.tab.listing.map { l in (0..<l.count).contains { l[$0].isPackage } } ?? false)

            p.goBack()
            await wait()
            check("뒤로 가면 홈", p.tab.path == home)
            check("앞으로 갈 수 있음", p.canGoForward)

            p.newTab()
            await wait(0.3)
            check("새 탭", p.tabs.count == 2 && p.current == 1)
            p.closeTab()
            check("탭 닫기", p.tabs.count == 1)

            p.goUp()
            await wait()
            check("위 폴더로 가면 온 폴더를 고름", p.selectedItems.first?.path == home)

            p.go(home)
            await wait()
            p.sort(by: .modified)
            check("정렬 바꾸기 (고친 날짜, 새것 먼저)", p.tab.sort == SortOrder(key: .modified, desc: true))
            p.sort(by: .name)

            p.setStop(.iconL)
            await wait(0.3)
            check("아이콘 보기", p.tab.stop == .iconL)
            p.stepStop(-10)
            p.setStop(.list)

            p.selectFirstRows(1)
            p.toggleQuickLook()
            await wait(1.2)
            check("Space 훑어보기가 뜸", QLPreviewPanel.sharedPreviewPanelExists() && QLPreviewPanel.shared().isVisible)
            p.toggleQuickLook()
            await wait(0.5)

            w.setLayout({ let i = NSMenuItem(); i.tag = PaneLayout.four.rawValue; return i }())
            await wait()
            check("4칸 나누기", w.panes.panes.count == 4 && w.panes.layout == .four)

            print(failed == 0 ? "모두 통과" : "실패 \(failed)개")
            exit(failed == 0 ? 0 : 1)
        }
    }
}
