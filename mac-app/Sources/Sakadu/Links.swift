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
            // 설정 › Link의 만들기 판이 열린다
            case .newFromPicked, .fromMarks: add(line.label + "…", line)
            default: add(line.label, line)
            }
        }
        menu.addItem(withTitle: "Link", action: nil, keyEquivalent: "").submenu = sub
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
                self.toast.show("연결한 Link가 없어요. 폴더를 두 개 이상 고르거나 연결할 폴더로 표시하면 새 Link를 만들 수 있어요")
                return
            }
            await self.manageLinks(links, member: first, in: window)
        }
    }

    private func linkLinePicked(_ pick: LinkPick) {
        let line = pick.line, targets = pick.targets
        switch line.kind {
        case .newFromPicked, .fromMarks:
            // 대상 폴더를 연결할 폴더로 넣고 만들기 판을 연다. 고른 폴더로 만드는 줄이었으면, 전에 표시해 둔 폴더도 함께 묶이니 알린다
            let picked = line.kind == .newFromPicked
            Task { [weak self] in
                let (result, others) = await Task.detached(priority: .userInitiated) { () -> (Result<String, CoreError>, Int) in
                    let result = FolderLink.mark(targets, on: true)
                    return (result, FolderLink.marks().count - targets.count)
                }.value
                if case .failure(let error) = result { self?.toast.show(error.message); return }
                NotificationCenter.default.post(name: .sakaduLinkMarksChanged, object: nil)
                guard let self else { return }
                delegate?.paneNewLink(self, note: picked && others > 0 ? "전에 표시해 둔 폴더 \(others)개도 아래에 있어요 · 함께 연결하지 않으려면 빼세요" : nil)
            }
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
    /// folder: Link 폴더 안에서 갈 곳 (몇 폴더에서만 보는 파일이 든 범위 폴더). 없으면 Link 폴더
    func openLink(_ link: FolderLink, at folder: String? = nil, selecting name: String? = nil) {
        focus()
        let source = tab, dir = tab.path
        Task { [weak self] in
            let valid = await Task.detached(priority: .userInitiated) { link.available && link.valid() }.value
            guard let self, self.tab === source, source.path == dir else { return }
            guard valid else {
                self.toast.show("‘\(link.name)’의 Link 폴더를 확인할 수 없어요 · \(link.path)", sticky: true)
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
                linkNote = ("‘\(link.name)’의 Link 폴더를 확인할 수 없어요 · \(link.path)", true)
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
                linkNote = ("‘\(link.name)’의 Link 폴더를 확인할 수 없어요 · \(link.path)", true)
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

    /// 만들기 판에 연결할 폴더를 더한다 (우클릭의 '연결할 폴더로 표시'와 같은 목록)
    func addLinkMarks(_ dirs: [String]) async {
        guard !dirs.isEmpty else { return }
        let result = await Task.detached(priority: .userInitiated) {
            let before = FolderLink.marks().count
            return FolderLink.mark(dirs, on: true).map { _ in FolderLink.marks().count > before }
        }.value
        switch result {
        case .success(true): linkNote = nil
        case .success(false): linkNote = ("이미 넣은 폴더예요: \(dirs.joined(separator: ", "))", false)
        case .failure(let error): linkNote = (error.message, true)
        }
        refreshLinks()
    }

    /// 만들 이름: 비워 두었으면 처음 이름
    var linkNameToMake: String {
        let typed = linkName.trimmingCharacters(in: .whitespacesAndNewlines)
        return typed.isEmpty ? FolderLink.newName : typed
    }

    /// 만들기 판의 이름과 폴더들로 parent 안에 Link를 만든다
    func makeLink(parent: String) async {
        let name = linkNameToMake
        // Link 함께 보기를 꺼 두었으면 연결한 폴더에 구역이 보이지 않는다고 알린다 (Windows와 같은 말)
        let tail = linkZones ? "" : " · Link 함께 보기가 꺼져 있어 구역은 보이지 않아요"
        let made = await linkWork { FolderLink.create(name: name, parent: parent, members: [], marked: true).map { "Link를 만들었어요 · \($0)" + tail } }
        if made { linkName = FolderLink.newName }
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

    /// 만들기 판의 폴더 더하기…
    func promptAddMarks() {
        let panel = NSOpenPanel()
        panel.message = "새 Link에 연결할 폴더를 골라 주세요."
        panel.prompt = "더하기"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        if let last = linkMarks.last {
            panel.directoryURL = URL(fileURLWithPath: (last as NSString).deletingLastPathComponent, isDirectory: true)
        }
        guard panel.runModal() == .OK else { return }
        let dirs = panel.urls.map(\.path)
        Task { await addLinkMarks(dirs) }
    }

    /// 만들기…: Link 폴더를 둘 곳을 고르고 만든다
    func promptMakeLink() {
        let panel = NSOpenPanel()
        panel.message = "‘Link - \(linkNameToMake)’ 폴더를 만들 곳을 골라 주세요. 이 위치를 볼 수 있는 사람은 Link 파일도 볼 수 있어요."
        panel.prompt = "Link 만들기"
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        if let first = linkMarks.first {
            panel.directoryURL = URL(fileURLWithPath: (first as NSString).deletingLastPathComponent, isDirectory: true)
        }
        guard panel.runModal() == .OK, let parent = panel.url?.path else { return }
        Task { await makeLink(parent: parent) }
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
    /// 설정 › Link: 함께 보기, 새 Link 만들기 판, Link마다 카드, 전 기록으로 되돌리기
    var linkSections: some View {
        Group {
            Section {
                Toggle("Link 함께 보기", isOn: $model.linkZones)
            } footer: {
                VStack(alignment: .leading, spacing: 4) {
                    Text("목록 아래에 Link 파일과 연결된 폴더의 파일을 함께 보여요. 끄면 모든 칸에서 숨겨요 (연결은 그대로). 보기 메뉴에서도 바꿔요.")
                    if let note = model.linkNote {
                        Text(note.text).foregroundStyle(note.failed ? .red : .secondary)
                    }
                }
                .font(.callout)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            LinkMakeSection(model: model)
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
            // 함께 볼 폴더가 모두 빠져 구역에서 볼 수 없게 된 파일: 어디 있는지 알려 준다
            if link.unseen > 0 {
                LabeledContent {
                    Button("열기") { model.openUnseen(link) }
                } label: {
                    Text("어디에도 안 보이는 항목 \(link.unseen)개")
                    Text("함께 보던 폴더가 모두 이 Link에서 빠졌어요 · 그 폴더를 다시 더하면 돌아와요 · 열어서 우클릭 → ‘함께 볼 폴더’로 바꿀 수도 있어요")
                }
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

/// 새 Link 만들기 판 (#168, Windows와 같은 판): 이름, 연결할 폴더들(표시해 둔 폴더. 앱이 켜 있는 동안만), 더하기, 만들기
private struct LinkMakeSection: View {
    @ObservedObject var model: SettingsModel
    @FocusState private var naming: Bool

    var body: some View {
        Section {
            LabeledContent {
                TextField("Link 이름", text: $model.linkName)
                    .labelsHidden()
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 180)
                    .focused($naming)
                    // 사이드바의 +나 우클릭 메뉴로 열었으면 이름 칸에 커서를 둔다
                    .task(id: model.namingLink) {
                        guard model.namingLink else { return }
                        model.namingLink = false
                        naming = true
                    }
            } label: {
                Text("이름")
                Text("구역 머리글과 사이드바에 보이는 이름 · Link 폴더의 이름은 ‘Link - 이름’이 돼요")
            }
            ForEach(model.linkMarks, id: \.self) { path in
                LabeledContent {
                    Button("빼기") { Task { await model.unmarkLinkFolder(path) } }
                } label: {
                    Text((path as NSString).lastPathComponent)
                    Text(path)
                }
            }
            LabeledContent {
                Button("더하기…") { model.promptAddMarks() }
            } label: {
                Text("폴더 더하기")
                Text("목록에서 폴더를 우클릭 → ‘Link’ → ‘연결할 폴더로 표시’로도 여기에 들어와요")
            }
            LabeledContent {
                if model.linkMarks.count >= 2 { Button("만들기…") { model.promptMakeLink() } }
            } label: {
                Text("Link 만들기")
                Text(model.linkMarks.count >= 2 ? "Link 폴더를 둘 곳을 골라요" : model.linkMarks.isEmpty ? "함께 볼 폴더를 둘 이상 더해 주세요" : "폴더를 하나 더 더해 주세요")
            }
            if !model.linkMarks.isEmpty {
                LabeledContent {
                    Button("모두 빼기") { Task { await model.clearLinkMarks() } }
                } label: {
                    Text("모두 빼기")
                    Text("이 목록에서만 없어져요 · 폴더는 그대로예요 · 목록은 사카두를 끄면 비워져요")
                }
            }
        } header: {
            Text("새 Link 만들기")
        }
    }
}
