import AppKit

extension Notification.Name {
    static let sakaduLinksChanged = Notification.Name("io.github.noddish.sakadu.linksChanged")
}

extension PaneViewController {
    /// 메뉴를 여는 동안 디스크에 묻지 않는다. 고른 폴더의 경로만 담고, 실제 확인은 메뉴를 누른 뒤에 한다.
    func addLinkMenu(to menu: NSMenu) {
        guard canChangeFiles else { return }
        let items = selectedItems
        guard !items.isEmpty, items.allSatisfy(\.isFolder) else { return }
        let title = items.count == 1 ? "Link 관리…" : "새 Link 만들기…"
        let item = NSMenuItem(title: title, action: #selector(linkMenuPicked(_:)), keyEquivalent: "")
        item.target = self
        item.representedObject = items.map(\.path)
        menu.addItem(item)
    }

    @objc private func linkMenuPicked(_ sender: NSMenuItem) {
        guard let paths = sender.representedObject as? [String], let first = paths.first,
              let window = view.window, window.attachedSheet == nil else { return }
        if paths.count > 1 {
            Task { await createLink(members: paths, in: window) }
            return
        }
        let source = tab, dir = tab.path
        Task { [weak self] in
            let links = await Task.detached(priority: .userInitiated) { FolderLink.list(member: first) }.value
            guard let self, self.tab === source, source.path == dir,
                  self.view.window === window, window.attachedSheet == nil else { return }
            guard !links.isEmpty else {
                self.toast.show("연결한 Link가 없어요. 폴더를 두 개 이상 고르면 새 Link를 만들 수 있어요")
                return
            }
            await self.manageLinks(links, member: first, in: window)
        }
    }

    private func createLink(members: [String], in window: NSWindow) async {
        let alert = NSAlert()
        alert.messageText = "새 Link 만들기"
        alert.informativeText = "고른 폴더 \(members.count)개에서 같은 Link 폴더를 볼 수 있어요. Link 이름을 적어 주세요."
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
            FolderLink.create(name: name, parent: parent, members: members)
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
