import AppKit

extension Notification.Name {
    static let sakaduLinksChanged = Notification.Name("io.github.noddish.sakadu.linksChanged")
}

/// 'Link' 하위 메뉴의 한 줄을 누르면 받는 것: 그 줄과 메뉴를 띄울 때의 대상 폴더
private struct LinkPick {
    let line: LinkMenuLine
    let targets: [String]
}

extension PaneViewController {
    /// 우클릭 'Link' 하위 메뉴 (Windows #145와 같은 줄과 말): [Link 관리] · [고른 폴더로 만들기] · 표시(풀기) ·
    /// [표시한 폴더와 만들기] | 있는 Link마다 더하기. 대상은 고른 폴더들, 고른 것이 없으면 이 칸의 폴더.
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
            add("Link 관리…", nil)
            sub.addItem(.separator())
        }
        for line in FolderLink.menuLines(targets: targets, siblings: items.count >= 2) {
            switch line.kind {
            case .separator: sub.addItem(.separator())
            // 이름과 위치를 묻는 창이 뜬다
            case .newFromPicked, .fromMarks: add(line.label + "…", line)
            default: add(line.label, line)
            }
        }
        menu.addItem(withTitle: "Link", action: nil, keyEquivalent: "").submenu = sub
    }

    @objc private func linkMenuPicked(_ sender: NSMenuItem) {
        guard let window = view.window, window.attachedSheet == nil else { return }
        if let pick = sender.representedObject as? LinkPick {
            linkLinePicked(pick, in: window)
            return
        }
        guard let paths = sender.representedObject as? [String], let first = paths.first else { return }
        let source = tab, dir = tab.path
        Task { [weak self] in
            let links = await Task.detached(priority: .userInitiated) { FolderLink.list(member: first) }.value
            guard let self, self.tab === source, source.path == dir,
                  self.view.window === window, window.attachedSheet == nil else { return }
            guard !links.isEmpty else {
                self.toast.show("연결한 Link가 없어요. 폴더를 두 개 이상 고르거나 연결할 폴더로 표시하면 새 Link를 만들 수 있어요")
                return
            }
            await self.manageLinks(links, member: first, in: window)
        }
    }

    private func linkLinePicked(_ pick: LinkPick, in window: NSWindow) {
        let line = pick.line, targets = pick.targets
        switch line.kind {
        case .newFromPicked:
            Task { await createLink(members: targets, in: window) }
        case .fromMarks:
            Task { await createLink(members: targets, total: line.count, marked: true, in: window) }
        case .mark, .unmark:
            let on = line.kind == .mark
            Task { [weak self] in
                let result = await Task.detached(priority: .userInitiated) { FolderLink.mark(targets, on: on) }.value
                switch result {
                case .success(let note): self?.toast.show(note)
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

    /// marked면 연결할 폴더로 표시한 폴더와 이어 만든다 (total은 모두 몇 개인지)
    private func createLink(members: [String], total: Int? = nil, marked: Bool = false, in window: NSWindow) async {
        let alert = NSAlert()
        alert.messageText = "새 Link 만들기"
        let which = marked ? "표시한 폴더까지 모두 \(total ?? members.count)개" : "고른 폴더 \(members.count)개"
        alert.informativeText = "\(which)에서 같은 Link 폴더를 볼 수 있어요. Link 이름을 적어 주세요."
        let nameField = NSTextField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
        nameField.setAccessibilityLabel("Link 이름")
        alert.accessoryView = nameField
        alert.addButton(withTitle: "위치 고르기…")
        alert.addButton(withTitle: "취소")
        alert.window.initialFirstResponder = nameField
        guard await alert.beginSheetModal(for: window) == .alertFirstButtonReturn else { return }
        let name = nameField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { toast.show("Link 이름을 적어 주세요"); return }

        let panel = NSOpenPanel()
        panel.message = "‘Link - \(name)’ 폴더를 만들 곳을 골라 주세요. 이 위치를 볼 수 있는 사람은 Link 파일도 볼 수 있어요."
        panel.prompt = "Link 만들기"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.directoryURL = URL(fileURLWithPath: tab.path, isDirectory: true)
        guard await panel.beginSheetModal(for: window) == .OK, let parent = panel.url?.path else { return }
        let result = await Task.detached(priority: .userInitiated) {
            FolderLink.create(name: name, parent: parent, members: members, marked: marked)
        }.value
        switch result {
        case .success(let path):
            NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
            // Link 함께 보기를 꺼 두었으면 연결한 폴더에 구역이 보이지 않는다고 알린다 (Windows와 같은 말)
            toast.show("Link를 만들었어요 · \(path)" + (linkZones ? "" : " · Link 함께 보기가 꺼져 있어 구역은 보이지 않아요"))
        case .failure(let error):
            toast.show(error.message, sticky: true)
        }
    }

    /// 이름이 같은 Link도 구별하도록 실제 폴더 경로를 함께 보인다. 폴더가 사라져도 연결은 끊을 수 있다.
    private func manageLinks(_ links: [FolderLink], member: String, in window: NSWindow) async {
        let alert = NSAlert()
        alert.messageText = "‘\((member as NSString).lastPathComponent)’의 Link"
        alert.informativeText = "열거나 연결을 끊을 Link를 골라 주세요."
        let picker = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 380, height: 26), pullsDown: false)
        picker.setAccessibilityLabel("연결된 Link")
        for link in links {
            let status = link.available ? "" : "(열 수 없음) "
            picker.addItem(withTitle: "\(status)\(link.name) · \(link.path)")
        }
        alert.accessoryView = picker
        alert.addButton(withTitle: "폴더 열기")
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "연결 끊기…")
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
    func openLink(_ link: FolderLink, selecting name: String? = nil) {
        focus()
        let source = tab, dir = tab.path
        Task { [weak self] in
            let valid = await Task.detached(priority: .userInitiated) { link.available && link.valid() }.value
            guard let self, self.tab === source, source.path == dir else { return }
            guard valid else {
                self.toast.show("‘\(link.name)’의 Link 폴더를 확인할 수 없어요 · \(link.path)", sticky: true)
                return
            }
            self.go(link.path, select: name)
            self.focus()
        }
    }

    /// 한 폴더에서만 빼는 일이 아니다. 모든 구성 폴더에서 연결이 사라진다고 알리고 확인을 받는다.
    func unlink(_ link: FolderLink) {
        guard let window = view.window, window.attachedSheet == nil else { return }
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "‘\(link.name)’의 연결을 끊을까요?"
        alert.informativeText = "연결된 폴더 \(link.members.count)개 모두에서 이 Link가 사라져요. 아래 폴더와 안에 있는 파일은 그대로 남아요.\n\n\(link.path)"
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "연결 끊기").hasDestructiveAction = true
        Task {
            guard await alert.beginSheetModal(for: window) == .alertSecondButtonReturn else { return }
            let result = await Task.detached(priority: .userInitiated) { link.remove() }.value
            switch result {
            case .success:
                NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
                toast.show("‘\(link.name)’의 연결을 끊었어요")
            case .failure(let error):
                toast.show(error.message, sticky: true)
            }
        }
    }
}
