import AppKit
import SwiftUI

extension Notification.Name {
    static let sakaduLinksChanged = Notification.Name("io.github.noddish.sakadu.linksChanged")
    /// 연결할 폴더 표시가 바뀌었다 (설정 › 링크의 폴더 판이 따라간다)
    static let sakaduLinkMarksChanged = Notification.Name("io.github.noddish.sakadu.linkMarksChanged")
}

/// 'Link' 하위 메뉴의 한 줄을 누르면 받는 것: 그 줄과 메뉴를 띄울 때의 대상 폴더
private struct LinkPick {
    let line: LinkMenuLine
    let targets: [String]
}

/// 모아 두는 폴더를 쓸 수 없을 때 Link 폴더를 둘 곳을 묻는다
@MainActor enum LinkPlace {
    static func pick(near dir: String?) -> String? {
        let panel = NSOpenPanel()
        panel.message = "링크 폴더를 만들 곳을 골라 주세요."
        panel.prompt = "여기에 만들기"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        if let dir { panel.directoryURL = URL(fileURLWithPath: (dir as NSString).deletingLastPathComponent, isDirectory: true) }
        return panel.runModal() == .OK ? panel.url?.path : nil
    }
}

extension PaneViewController {
    /// 우클릭 'Link' 하위 메뉴 (Windows #145와 같은 줄과 말): [Link 관리] · [고른 폴더 연결하기] · 표시(풀기) ·
    /// [표시한 폴더와 연결하기] | 있는 Link마다 더하기. 대상은 고른 폴더들, 고른 것이 없으면 이 칸의 폴더.
    /// 메뉴를 여는 동안 고른 폴더에는 묻지 않는다 (Link 기록 파일만 읽는다). 실제 폴더 확인은 줄을 누른 뒤에 한다.
    func addLinkMenu(to menu: NSMenu) {
        guard canChangeFiles, !tab.isStart else { return }
        let items = selectedItems
        guard items.allSatisfy(\.isFolder) else { return }
        let targets = items.isEmpty ? [tab.path] : items.map(\.path)
        let sub = NSMenu()
        sub.autoenablesItems = false
        func add(_ title: String, _ line: LinkMenuLine?) {
            let item = NSMenuItem(title: title, action: #selector(linkMenuPicked(_:)), keyEquivalent: "")
            item.target = self
            if let line { item.representedObject = LinkPick(line: line, targets: targets) } else { item.representedObject = targets }
            item.state = line?.checked == true ? .on : .off
            item.isEnabled = line?.enabled ?? true
            sub.addItem(item)
        }
        if targets.count == 1 {
            add("링크 관리…", nil)
            sub.addItem(.separator())
        }
        for line in FolderLink.menuLines(targets: targets, siblings: items.count >= 2) {
            switch line.kind {
            case .separator: sub.addItem(.separator())
            default: add(line.label, line)
            }
        }
        menu.addItem(withTitle: "링크", action: nil, keyEquivalent: "").submenu = sub
    }

    @objc private func linkMenuPicked(_ sender: NSMenuItem) {
        guard let window = view.window, window.attachedSheet == nil else { return }
        if let pick = sender.representedObject as? LinkPick {
            linkLinePicked(pick)
            return
        }
        guard let paths = sender.representedObject as? [String], let first = paths.first else { return }
        let source = tab, dir = tab.path
        Task { [weak self] in
            let links = await Task.detached(priority: .userInitiated) { FolderLink.list(member: first) }.value
            guard let self, self.tab === source, source.path == dir,
                  self.view.window === window, window.attachedSheet == nil else { return }
            guard !links.isEmpty else {
                self.toast.show("이 폴더에는 링크가 없어요")
                return
            }
            await self.manageLinks(links, member: first, in: window)
        }
    }

    private func linkLinePicked(_ pick: LinkPick) {
        let line = pick.line, targets = pick.targets
        switch line.kind {
        case .newFromPicked, .fromMarks:
            linkNow(targets, marked: line.kind == .fromMarks)
        case .mark, .unmark:
            let on = line.kind == .mark
            Task { [weak self] in
                let result = await Task.detached(priority: .userInitiated) { FolderLink.mark(targets, on: on) }.value
                switch result {
                case .success(let note):
                    NotificationCenter.default.post(name: .sakaduLinkMarksChanged, object: nil)
                    self?.toast.show(note)
                case .failure(let error): self?.toast.show(error.message)
                }
            }
        case .add:
            guard let id = line.id else { return }
            Task { [weak self] in
                let result = await Task.detached(priority: .userInitiated) { FolderLink.add(id: id, targets: targets) }.value
                switch result {
                case .success(let note):
                    NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
                    self?.toast.show(note)
                case .failure(let error): self?.toast.show(error.message, sticky: true)
                }
            }
        case .separator: break
        }
    }

    /// 폴더들을 바로 연결한다 (marked면 표시해 둔 폴더와 이어). 모아 두는 폴더(홈의 LINK)에 만들고 이름을 바로 고치게 한다.
    /// 그 폴더를 쓸 수 없으면 둘 곳을 묻는다 (Windows와 같다)
    func linkNow(_ dirs: [String], marked: Bool) {
        Task { [weak self] in
            let result = await Task.detached(priority: .userInitiated) { FolderLink.createAtHome(name: FolderLink.newName, members: dirs, marked: marked) }.value
            guard let self else { return }
            switch result {
            case .success(.some(let folder)): await linked(folder)
            case .success(.none): await linkAtPicked(dirs, marked: marked)
            case .failure(let error): toast.show(error.message, sticky: true)
            }
        }
    }

    private func linkAtPicked(_ dirs: [String], marked: Bool) async {
        guard let parent = LinkPlace.pick(near: dirs.first) else { return }
        let result = await Task.detached(priority: .userInitiated) { FolderLink.create(name: FolderLink.newName, parent: parent, members: dirs, marked: marked) }.value
        switch result {
        case .success(let folder): await linked(folder)
        case .failure(let error): toast.show(error.message, sticky: true)
        }
    }

    /// 연결했다: 알리고, 만든 Link의 이름을 바로 고치게 한다
    private func linked(_ folder: String) async {
        let members = await Task.detached(priority: .userInitiated) { FolderLink.of(folder: folder)?.members ?? [] }.value
        delegate?.paneDidLink(self, folder: folder, members: members)
        NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
        NotificationCenter.default.post(name: .sakaduLinkMarksChanged, object: nil)
        toast.show("폴더 \(members.count)개를 연결했어요" + (linkZones ? "" : " · 링크 함께 보기가 꺼져 있어요"))
    }

    /// 이름이 같은 Link도 구별하도록 실제 폴더 경로를 함께 보인다. 폴더가 사라져도 연결은 끊을 수 있다.
    private func manageLinks(_ links: [FolderLink], member: String, in window: NSWindow) async {
        let alert = NSAlert()
        alert.messageText = "‘\((member as NSString).lastPathComponent)’ 폴더의 링크"
        let picker = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 380, height: 26), pullsDown: false)
        picker.setAccessibilityLabel("링크")
        for link in links {
            let status = link.available ? "" : "(열 수 없음) "
            picker.addItem(withTitle: "\(status)\(link.name) · \(link.path)")
        }
        alert.accessoryView = picker
        alert.addButton(withTitle: "폴더 열기")
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "링크 끊기…")
        let action = await alert.beginSheetModal(for: window)
        let i = picker.indexOfSelectedItem
        guard links.indices.contains(i) else { return }
        switch action {
        case .alertFirstButtonReturn: openLink(links[i])
        case .alertThirdButtonReturn: unlink(links[i])
        default: break
        }
    }

    /// 경로만 같고 다른 폴더로 바뀌어 있을 수 있다. 열기 직전에 기록과 파일 번호를 다시 확인한다.
    /// folder: Link 폴더 안에서 갈 곳 (몇 폴더에서만 보는 파일이 든 범위 폴더). 없으면 Link 폴더
    func openLink(_ link: FolderLink, at folder: String? = nil, selecting name: String? = nil) {
        focus()
        let source = tab, dir = tab.path
        Task { [weak self] in
            let valid = await Task.detached(priority: .userInitiated) { link.available && link.valid() }.value
            guard let self, self.tab === source, source.path == dir else { return }
            guard valid else {
                self.toast.show("‘\(link.name)’의 링크 폴더를 확인할 수 없어요 · \(link.path)", sticky: true)
                return
            }
            self.go(folder ?? link.path, select: name)
            self.focus()
        }
    }

    /// 한 폴더에서만 빼는 일이 아니다. 모든 구성 폴더에서 연결이 사라진다고 알리고 확인을 받는다.
    func unlink(_ link: FolderLink) {
        guard let window = view.window, window.attachedSheet == nil else { return }
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "‘\(link.name)’ 링크를 끊을까요?"
        alert.informativeText = "파일은 그대로 남아요.\n\n\(link.path)"
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "링크 끊기").hasDestructiveAction = true
        Task {
            guard await alert.beginSheetModal(for: window) == .alertSecondButtonReturn else { return }
            let result = await Task.detached(priority: .userInitiated) { link.remove() }.value
            switch result {
            case .success:
                NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
                toast.show("‘\(link.name)’ 링크를 끊었어요")
            case .failure(let error):
                toast.show(error.message, sticky: true)
            }
        }
    }
}

// MARK: - 설정 › Link (Windows 설정 › Link와 같은 일)

extension SettingsModel {
    /// Link 목록·표시·전 기록을 다시 읽는다 (Link 폴더를 확인하느라 디스크에 묻기에 뒷줄에서)
    func refreshLinks() {
        linkRefresh += 1
        let turn = linkRefresh, kept = linkTray, near = side?.linkFolders() ?? []
        Task { [weak self] in
            let (list, marks, tray, prev) = await Task.detached(priority: .userInitiated) {
                (FolderLink.list(member: nil), FolderLink.marks(), FolderLink.boardTray(kept: kept, near: near), FolderLink.hasPrevious())
            }.value
            // 그 사이 다시 읽기를 시작했으면 이 결과는 옛것이다 (LinkShelf.load와 같다)
            guard let self, turn == linkRefresh else { return }
            links = list
            linkMarks = marks
            linkTray = tray
            linkHasPrev = prev
        }
    }

    /// 한 일을 뒷줄에서 하고 알림을 남긴다. 되면 Link가 바뀌었다고 알리고 다시 읽는다. 됐으면 true
    @discardableResult
    func linkWork(_ work: @escaping @Sendable () -> Result<String, CoreError>) async -> Bool {
        let result = await Task.detached(priority: .userInitiated) { work() }.value
        switch result {
        case .success(let note):
            linkNote = (note, false)
            NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
        case .failure(let error):
            linkNote = (error.message, true)
        }
        refreshLinks()
        if case .success = result { return true }
        return false
    }

    func openLinkFolder(_ path: String) { side?.openFolder(path) }

    /// Link 폴더를 연다. 카드를 읽은 뒤 옮겨지거나 바뀌었을 수 있어 열기 직전에 기록과 파일 번호를 다시 확인한다 (우클릭의 openLink와 같다)
    func openLink(_ link: FolderLink) {
        Task { [weak self] in
            let valid = await Task.detached(priority: .userInitiated) { link.available && link.valid() }.value
            guard let self else { return }
            guard valid else {
                linkNote = ("‘\(link.name)’의 링크 폴더를 확인할 수 없어요 · \(link.path)", true)
                refreshLinks()
                return
            }
            side?.openFolder(link.path)
        }
    }

    /// 어디에도 안 보이는 항목이 있는 폴더를 연다
    func openUnseen(_ link: FolderLink) {
        Task { [weak self] in
            let folder = await Task.detached(priority: .userInitiated) { link.unseenFolder() }.value
            guard let self else { return }
            guard let folder else {
                linkNote = ("‘\(link.name)’의 링크 폴더를 확인할 수 없어요 · \(link.path)", true)
                refreshLinks()
                return
            }
            side?.openFolder(folder)
        }
    }

    func renameLink(_ link: FolderLink, to name: String) async { await linkWork { link.rename(name) } }

    func relocateLink(_ link: FolderLink, to folder: String) async { await linkWork { link.relocate(to: folder) } }

    func removeLinkMember(_ link: FolderLink, _ member: String) async { await linkWork { link.removeMember(member) } }

    func addLinkFolders(_ link: FolderLink, _ dirs: [String]) async {
        guard !dirs.isEmpty else { return }
        let id = link.id
        await linkWork { FolderLink.add(id: id, targets: dirs) }
        // 그림만으로 알 수 있는 일은 알리지 않는다: 더 알 것이 붙었을 때만 남긴다 (Windows와 같다)
        if linkNote?.text == "‘\(link.name)’에 연결했어요" { linkNote = nil }
    }

    func unlinkFromSettings(_ link: FolderLink) async {
        await linkWork { link.remove().map { "‘\(link.name)’ 링크를 끊었어요 · 파일은 \(link.path)에 그대로 있어요" } }
    }

    /// 그림판의 자리 (폴더와 링크의 수로 정해진다)
    func linkPlan(width: CGFloat) -> LinkBoardPlan {
        LinkBoardPlan(folders: linkTray.count, links: links.map { ($0.members.count, $0.unseen > 0) }, width: width)
    }

    /// 판의 폴더를 골라 두거나 푼다 (우클릭의 '연결할 폴더로 표시'와 같은 목록)
    func pickLinkFolder(_ dir: String) async { await markLinkFolders([dir], on: !linkMarks.contains(dir)) }

    func markLinkFolders(_ dirs: [String], on: Bool) async {
        guard !dirs.isEmpty else { return }
        let result = await Task.detached(priority: .userInitiated) { FolderLink.mark(dirs, on: on) }.value
        if case .failure(let error) = result { linkNote = (error.message, true) } else { linkNote = nil }
        refreshLinks()
    }

    /// 폴더들을 바로 연결하고 이름을 그 자리에서 고치게 한다 (marked면 골라 둔 폴더들). parent를 주면 그 안에, 아니면 모아 두는 폴더(홈의 LINK)에 만든다.
    /// 모아 두는 폴더를 쓸 수 없으면 둘 곳을 묻는다
    func linkFolders(_ dirs: [String], marked: Bool = false, parent: String? = nil) async {
        let made: Result<String?, CoreError> = await Task.detached(priority: .userInitiated) {
            guard let parent else { return FolderLink.createAtHome(name: FolderLink.newName, members: dirs, marked: marked) }
            return FolderLink.create(name: FolderLink.newName, parent: parent, members: dirs, marked: marked).map(Optional.some)
        }.value
        switch made {
        case .success(.some(let folder)):
            // 링크 함께 보기를 꺼 두었으면 연결한 폴더에 구역이 보이지 않는다고 알린다 (Windows와 같은 말)
            linkNote = linkZones ? nil : ("링크 함께 보기가 꺼져 있어요", false)
            namingLink = folder
            NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
        case .success(.none):
            if let place = LinkPlace.pick(near: dirs.first ?? linkMarks.first) { await linkFolders(dirs, marked: marked, parent: place) }
            return
        case .failure(let error): linkNote = (error.message, true)
        }
        refreshLinks()
    }

    func undoLinks() async { await linkWork { FolderLink.undo() } }

    // 묻는 창 (설정 창 위의 맥 기본 창)

    func promptAddFolder(_ link: FolderLink) {
        let panel = NSOpenPanel()
        panel.message = "‘\(link.name)’에 연결할 폴더를 골라 주세요."
        panel.prompt = "연결"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        if let first = link.members.first {
            panel.directoryURL = URL(fileURLWithPath: (first as NSString).deletingLastPathComponent, isDirectory: true)
        }
        guard panel.runModal() == .OK else { return }
        let dirs = panel.urls.map(\.path)
        Task { await addLinkFolders(link, dirs) }
    }

    /// 찾을 수 없는 Link 폴더의 옮긴 곳을 고른다 (Windows '다시 고르기…'). 원래 자리의 위 폴더에서 연다
    func promptRelocate(_ link: FolderLink) {
        let panel = NSOpenPanel()
        panel.message = "‘\(link.name)’의 링크 폴더를 옮긴 곳에서 골라 주세요."
        panel.prompt = "다시 잇기"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.directoryURL = URL(fileURLWithPath: (link.path as NSString).deletingLastPathComponent, isDirectory: true)
        guard panel.runModal() == .OK, let dir = panel.url?.path else { return }
        Task { await relocateLink(link, to: dir) }
    }

    func promptUnlink(_ link: FolderLink) {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "‘\(link.name)’ 링크를 끊을까요?"
        alert.informativeText = "파일은 그대로 남아요.\n\n\(link.path)"
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "끊기").hasDestructiveAction = true
        guard alert.runModal() == .alertSecondButtonReturn else { return }
        Task { await unlinkFromSettings(link) }
    }

    /// 폴더 판의 더하기: 고른 폴더들을 판에 골라 둔다
    func promptAddMarks() {
        let panel = NSOpenPanel()
        panel.message = "연결할 폴더를 골라 주세요."
        panel.prompt = "더하기"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        if let last = linkMarks.last {
            panel.directoryURL = URL(fileURLWithPath: (last as NSString).deletingLastPathComponent, isDirectory: true)
        }
        guard panel.runModal() == .OK else { return }
        let dirs = panel.urls.map(\.path)
        Task { await markLinkFolders(dirs, on: true) }
    }

    func promptUndo() {
        let alert = NSAlert()
        alert.messageText = "링크를 바로 전 기록으로 되돌릴까요?"
        alert.informativeText = "파일과 폴더는 건드리지 않아요. 한 번 더 되돌리면 지금으로 돌아와요."
        alert.addButton(withTitle: "되돌리기")
        alert.addButton(withTitle: "취소")
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        Task { await undoLinks() }
    }
}

extension SettingsView {
    /// 설정 › 링크: 폴더 그림을 끌어 잇는 판, 그 아래에 함께 보기와 전 기록으로 되돌리기
    var linkPage: some View {
        VStack(spacing: 0) {
            LinkBoard(model: model)
                .frame(width: 420, height: model.linkPlan(width: 420).height)
                .padding(.top, 14)
            if model.links.isEmpty && !model.linkHasPrev {
                Color.clear.frame(height: 20)
            } else {
                Form {
                    Section {
                        if !model.links.isEmpty { Toggle("링크 함께 보기", isOn: $model.linkZones) }
                        if model.linkHasPrev {
                            LabeledContent("전 기록으로 되돌리기") { Button("되돌리기…") { model.promptUndo() } }
                        }
                    }
                }
                .formStyle(.grouped)
            }
        }
        .onAppear { model.refreshLinks() }
        .onReceive(NotificationCenter.default.publisher(for: .sakaduLinksChanged)) { _ in model.refreshLinks() }
        .onReceive(NotificationCenter.default.publisher(for: .sakaduLinkMarksChanged)) { _ in model.refreshLinks() }
    }
}
