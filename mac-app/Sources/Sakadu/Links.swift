import AppKit
import SwiftUI

extension Notification.Name {
    static let sakaduLinksChanged = Notification.Name("io.github.noddish.sakadu.linksChanged")
    /// 연결할 폴더 표시가 바뀌었다 (설정 › Link의 연결할 준비가 따라간다)
    static let sakaduLinkMarksChanged = Notification.Name("io.github.noddish.sakadu.linkMarksChanged")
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

// MARK: - 설정 › Link (Windows 설정 › Link와 같은 일)

extension SettingsModel {
    /// Link 목록·표시·전 기록을 다시 읽는다 (Link 폴더를 확인하느라 디스크에 묻기에 뒷줄에서)
    func refreshLinks() {
        linkRefresh += 1
        let turn = linkRefresh
        Task { [weak self] in
            let (list, marks, prev) = await Task.detached(priority: .userInitiated) {
                (FolderLink.list(member: nil), FolderLink.marks(), FolderLink.hasPrevious())
            }.value
            // 그 사이 다시 읽기를 시작했으면 이 결과는 옛것이다 (LinkShelf.load와 같다)
            guard let self, turn == linkRefresh else { return }
            links = list
            linkMarks = marks
            linkHasPrev = prev
        }
    }

    /// 한 일을 뒷줄에서 하고 알림을 남긴다. 되면 Link가 바뀌었다고 알리고 다시 읽는다
    func linkWork(_ work: @escaping @Sendable () -> Result<String, CoreError>) async {
        let result = await Task.detached(priority: .userInitiated) { work() }.value
        switch result {
        case .success(let note):
            linkNote = (note, false)
            NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
        case .failure(let error):
            linkNote = (error.message, true)
        }
        refreshLinks()
    }

    func openLinkFolder(_ path: String) { side?.openFolder(path) }

    /// Link 폴더를 연다. 카드를 읽은 뒤 옮겨지거나 바뀌었을 수 있어 열기 직전에 기록과 파일 번호를 다시 확인한다 (우클릭의 openLink와 같다)
    func openLink(_ link: FolderLink) {
        Task { [weak self] in
            let valid = await Task.detached(priority: .userInitiated) { link.available && link.valid() }.value
            guard let self else { return }
            guard valid else {
                linkNote = ("‘\(link.name)’의 Link 폴더를 확인할 수 없어요 · \(link.path)", true)
                refreshLinks()
                return
            }
            side?.openFolder(link.path)
        }
    }

    func renameLink(_ link: FolderLink, to name: String) async { await linkWork { link.rename(name) } }

    func relocateLink(_ link: FolderLink, to folder: String) async { await linkWork { link.relocate(to: folder) } }

    func removeLinkMember(_ link: FolderLink, _ member: String) async { await linkWork { link.removeMember(member) } }

    func addLinkFolders(_ link: FolderLink, _ dirs: [String]) async {
        guard !dirs.isEmpty else { return }
        let id = link.id
        await linkWork { FolderLink.add(id: id, targets: dirs) }
    }

    func unlinkFromSettings(_ link: FolderLink) async {
        await linkWork { link.remove().map { "‘\(link.name)’ Link를 끊었어요 · 파일은 \(link.path)에 그대로 있어요" } }
    }

    func unmarkLinkFolder(_ path: String) async { await linkWork { FolderLink.mark([path], on: false) } }

    func clearLinkMarks() async {
        await linkWork {
            FolderLink.clearMarks()
            return .success("연결 표시를 모두 풀었어요")
        }
    }

    func makeLinkFromMarks(name: String, parent: String) async {
        await linkWork { FolderLink.create(name: name, parent: parent, members: [], marked: true).map { "Link를 만들었어요 · \($0)" } }
    }

    func undoLinks() async { await linkWork { FolderLink.undo() } }

    // 묻는 창 (설정 창 위의 맥 기본 창)

    func promptRename(_ link: FolderLink) {
        let alert = NSAlert()
        alert.messageText = "‘\(link.name)’ 이름 바꾸기"
        alert.informativeText = "구역 머리글에 보이는 이름이에요. Link 폴더 이름은 그대로예요."
        let field = NSTextField(string: link.name)
        field.frame = NSRect(x: 0, y: 0, width: 300, height: 24)
        field.setAccessibilityLabel("Link 이름")
        alert.accessoryView = field
        alert.addButton(withTitle: "바꾸기")
        alert.addButton(withTitle: "취소")
        alert.window.initialFirstResponder = field
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        let name = field.stringValue
        Task { await renameLink(link, to: name) }
    }

    func promptAddFolder(_ link: FolderLink) {
        let panel = NSOpenPanel()
        panel.message = "‘\(link.name)’에 연결할 폴더를 골라 주세요."
        panel.prompt = "연결하기"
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
        panel.message = "‘\(link.name)’의 Link 폴더를 옮긴 곳에서 골라 주세요."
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
        alert.messageText = "‘\(link.name)’ Link를 끊을까요?"
        alert.informativeText = "연결된 폴더 \(link.members.count)개에서 Link 구역만 없어져요. Link 폴더와 그 안의 파일은 그대로 남아요.\n\n\(link.path)"
        alert.addButton(withTitle: "취소")
        alert.addButton(withTitle: "끊기").hasDestructiveAction = true
        guard alert.runModal() == .alertSecondButtonReturn else { return }
        Task { await unlinkFromSettings(link) }
    }

    func promptMakeFromMarks() {
        let alert = NSAlert()
        alert.messageText = "새 Link 만들기"
        alert.informativeText = "표시한 폴더 \(linkMarks.count)개에서 같은 Link 폴더를 볼 수 있어요. Link 이름을 적어 주세요."
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 300, height: 24))
        field.setAccessibilityLabel("Link 이름")
        alert.accessoryView = field
        alert.addButton(withTitle: "위치 고르기…")
        alert.addButton(withTitle: "취소")
        alert.window.initialFirstResponder = field
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        let name = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { linkNote = ("Link 이름을 적어 주세요", true); return }
        let panel = NSOpenPanel()
        panel.message = "‘Link - \(name)’ 폴더를 만들 곳을 골라 주세요. 이 위치를 볼 수 있는 사람은 Link 파일도 볼 수 있어요."
        panel.prompt = "Link 만들기"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        if let first = linkMarks.first {
            panel.directoryURL = URL(fileURLWithPath: (first as NSString).deletingLastPathComponent, isDirectory: true)
        }
        guard panel.runModal() == .OK, let parent = panel.url?.path else { return }
        Task { await makeLinkFromMarks(name: name, parent: parent) }
    }

    func promptUndo() {
        let alert = NSAlert()
        alert.messageText = "Link 연결을 바로 전 기록으로 되돌릴까요?"
        alert.informativeText = "파일과 폴더는 건드리지 않아요. 한 번 더 되돌리면 지금으로 돌아와요."
        alert.addButton(withTitle: "되돌리기")
        alert.addButton(withTitle: "취소")
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        Task { await undoLinks() }
    }
}

extension SettingsView {
    /// 설정 › Link: 함께 보기, 연결할 준비(표시한 폴더), Link마다 카드, 전 기록으로 되돌리기
    var linkSections: some View {
        Group {
            Section {
                Toggle("Link 함께 보기", isOn: $model.linkZones)
            } footer: {
                VStack(alignment: .leading, spacing: 4) {
                    Text("연결된 폴더를 열면 목록 아래에 Link 파일을 함께 보여요. 끄면 모든 칸에서 숨겨요 (연결은 그대로). 보기 메뉴에서도 바꿔요.")
                    if let note = model.linkNote {
                        Text(note.text).foregroundStyle(note.failed ? .red : .secondary)
                    }
                }
                .font(.callout)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            if !model.linkMarks.isEmpty { linkMarksSection }
            if model.links.isEmpty {
                Section {
                    LabeledContent {
                        EmptyView()
                    } label: {
                        Text("Link가 없어요")
                        Text("폴더를 우클릭 → ‘Link’에서 연결할 폴더를 표시하고, 다른 폴더에서 이어 만들어요")
                    }
                }
            }
            ForEach(model.links, id: \.id) { link in linkCard(link) }
            if model.linkHasPrev {
                Section {
                    LabeledContent {
                        Button("되돌리기…") { model.promptUndo() }
                    } label: {
                        Text("전 기록으로 되돌리기")
                        Text("마지막으로 바꾸기 바로 전의 Link 연결로 · 파일은 건드리지 않아요")
                    }
                } header: {
                    Text("기록")
                }
            }
        }
        .onAppear { model.refreshLinks() }
        .onReceive(NotificationCenter.default.publisher(for: .sakaduLinksChanged)) { _ in model.refreshLinks() }
        .onReceive(NotificationCenter.default.publisher(for: .sakaduLinkMarksChanged)) { _ in model.refreshLinks() }
    }

    private var linkMarksSection: some View {
        Section {
            ForEach(model.linkMarks, id: \.self) { path in
                LabeledContent {
                    Button("빼기") { Task { await model.unmarkLinkFolder(path) } }
                } label: {
                    Text((path as NSString).lastPathComponent)
                    Text(path)
                }
            }
            LabeledContent {
                if model.linkMarks.count >= 2 { Button("만들기…") { model.promptMakeFromMarks() } }
            } label: {
                if model.linkMarks.count >= 2 {
                    Text("Link 만들기")
                    Text("표시한 폴더 \(model.linkMarks.count)개를 한꺼번에 연결해요 · Link 폴더를 둘 곳을 골라요")
                } else {
                    Text("폴더를 하나 더 표시해 주세요")
                    Text("다른 폴더에서 우클릭 → ‘Link’ → ‘연결할 폴더로 표시’")
                }
            }
            LabeledContent {
                Button("모두 풀기") { Task { await model.clearLinkMarks() } }
            } label: {
                Text("표시 모두 풀기")
                Text("표시만 없어져요 · 폴더는 그대로예요 · 표시는 사카두를 끄면 사라져요")
            }
        } header: {
            Text("연결할 준비")
        }
    }

    private func linkCard(_ link: FolderLink) -> some View {
        Section {
            LabeledContent {
                if link.available {
                    Button("열기") { model.openLink(link) }
                } else {
                    Button("다시 고르기…") { model.promptRelocate(link) }
                }
            } label: {
                Text((link.path as NSString).lastPathComponent)
                Text(link.available ? "\(link.path) · 파일은 모두 여기 한 곳에 있어요" : "\(link.path) · 찾을 수 없어요 · 옮겨졌거나 지워졌어요 · 옮긴 곳을 고르면 다시 이어져요")
            }
            LabeledContent {
                Button("이름 바꾸기") { model.promptRename(link) }
            } label: {
                Text("이름")
                Text("구역 머리글에 보이는 이름 · 폴더 이름은 그대로예요")
            }
            ForEach(link.members, id: \.self) { member in
                LabeledContent {
                    Menu("관리") {
                        Button("새 탭에서 열기") { model.openLinkFolder(member) }
                        Button("이 Link에서 빼기") { Task { await model.removeLinkMember(link, member) } }
                    }
                    .fixedSize()
                } label: {
                    Text((member as NSString).lastPathComponent)
                    Text(model.linkZones ? "\(member) · 이 폴더의 목록 아래에 Link 파일이 보여요" : "\(member) · Link 함께 보기를 꺼 두어 목록 아래에 보이지 않아요")
                }
            }
            LabeledContent {
                Button("더하기…") { model.promptAddFolder(link) }
            } label: {
                Text("폴더 더하기")
                Text("다른 폴더도 이 Link에 연결해요")
            }
            LabeledContent {
                Button("끊기…") { model.promptUnlink(link) }
            } label: {
                Text("Link 끊기")
                Text("연결만 끊어요 · Link 폴더와 그 안의 파일은 그대로 남아요")
            }
        } header: {
            Text("Link · \(link.name)")
        }
    }
}
