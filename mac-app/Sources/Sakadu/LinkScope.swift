import AppKit

// 파일마다 함께 볼 폴더 정하기 (#168): Link 파일의 우클릭 › 함께 볼 폴더, Link에 넣은 뒤 알림의 '범위 바꾸기'.
// 줄과 말, 옮기는 규칙은 공용 코드다 (sakadu::ui::link_menu, link_scopes. Windows와 같다)

/// '함께 볼 폴더'의 한 줄을 누르면 받는 것: 그 줄, 메뉴를 띄울 때의 Link와 파일들
private struct ScopePick {
    let menu: ScopeMenu
    let line: ScopeMenu.Line
    let paths: [String]
}

extension PaneViewController {
    /// Link 파일들의 '함께 볼 폴더' 줄. 고를 것이 없으면(한 Link의 파일이 아니거나 묶인 폴더가 둘) nil.
    /// here는 지금 보는 묶인 폴더 (Link 폴더를 직접 열었으면 nil). 폴더에는 묻지 않는다 (Link 기록만 읽는다)
    func scopeItem(paths: [String], here: String?) -> NSMenuItem? {
        guard let menu = FolderLink.scopeMenu(paths: paths, here: here) else { return nil }
        let item = NSMenuItem(title: "함께 볼 폴더", action: nil, keyEquivalent: "")
        item.submenu = scopeLines(menu, paths: paths)
        return item
    }

    private func scopeLines(_ menu: ScopeMenu, paths: [String]) -> NSMenu {
        let out = NSMenu(title: "함께 볼 폴더")
        out.autoenablesItems = false
        for line in menu.lines {
            let item = NSMenuItem(title: line.label, action: #selector(scopePicked(_:)), keyEquivalent: "")
            item.target = self
            item.state = line.checked ? .on : .off
            item.representedObject = ScopePick(menu: menu, line: line, paths: paths)
            out.addItem(item)
        }
        return out
    }

    @objc private func scopePicked(_ sender: NSMenuItem) {
        guard let pick = sender.representedObject as? ScopePick else { return }
        let menu = pick.menu, here = menu.here.map { menu.members[$0] }
        guard pick.line.picks else { return setScope(id: menu.id, paths: pick.paths, dirs: pick.line.dirs, here: here) }
        guard let window = view.window, window.attachedSheet == nil else { return }
        Task { [weak self] in
            let sheet = ScopeSheet(menu)
            guard await sheet.alert.beginSheetModal(for: window) == .alertFirstButtonReturn else { return }
            self?.setScope(id: menu.id, paths: pick.paths, dirs: sheet.dirs, here: here)
        }
    }

    /// Link 파일 paths를 묶인 폴더 dirs에서만 보이게 옮긴다 (모두면 모두). ⌘Z로 되돌릴 수 있다
    func setScope(id: String, paths: [String], dirs: [String], here: String?) {
        endRename()
        let dir = tab.path
        watch("옮기는 중") { FileDesk.shared.linkScope(id: id, paths: paths, dirs: dirs, here: here, done: $0) } then: { [weak self] o in
            // 새 범위를 적었을 수 있다: 열린 구역이 모두 다시 읽는다
            NotificationCenter.default.post(name: .sakaduLinksChanged, object: nil)
            guard let self else { return }
            notify(o)
            // Link 폴더나 범위 폴더를 직접 열어 옮겼으면 이 목록에서도 빠진다
            if tab.path == dir, here == nil { reload() }
        }
    }

    /// Link 폴더 dest에 넣은 뒤의 알림: 묶인 폴더 모두에서 보인다고 알리고, 좁힐 수 있으면 '범위 바꾸기' 단추를 붙인다.
    /// Link 폴더가 아니거나 고를 것이 없으면(묶인 폴더가 둘) nil
    func scopeOffer(_ o: JobOutcome, into dest: String) -> (note: String, action: ToastView.Action)? {
        guard !o.failed, o.undoRev != nil, let note = o.note, !o.select.isEmpty else { return nil }
        let paths = o.select.map { (dest as NSString).appendingPathComponent($0) }
        let here = linkShelf.current?.path == dest ? linkShelf.current?.here : nil
        // 첫 줄 '모두'에 체크가 있어야 Link 폴더 바로 아래에 넣은 것이다 (범위 폴더에 넣었으면 이미 좁다)
        guard let menu = FolderLink.scopeMenu(paths: paths, here: here), menu.lines.first?.checked == true else { return nil }
        return (note + " · 모두 함께 봐요", ToastView.Action(title: "범위 바꾸기") { [weak self] button in
            guard let self else { return }
            // 알림이 떠 있는 사이 Link가 바뀌었을 수 있다: 줄은 누른 지금 다시 만든다
            guard let menu = FolderLink.scopeMenu(paths: paths, here: here) else {
                toast.show("그사이 Link가 바뀌었어요 · 다시 골라 주세요")
                return
            }
            scopeLines(menu, paths: paths).popUp(positioning: nil, at: NSPoint(x: 0, y: -Tok.spXS), in: button)
        })
    }
}

/// '여럿 고르기…': 함께 볼 폴더를 켜고 끄는 창. 지금 폴더는 늘 함께 보므로 줄이 없다 (Windows와 같다)
@MainActor final class ScopeSheet: NSObject {
    let alert = NSAlert()
    private let menu: ScopeMenu
    private(set) var boxes: [(member: Int, button: NSButton)] = []

    init(_ menu: ScopeMenu) {
        self.menu = menu
        super.init()
        alert.messageText = "함께 볼 폴더 고르기"
        alert.informativeText = menu.here.map { "‘\(menu.names[$0])’ 폴더와 함께 볼 폴더를 골라 주세요. 고르지 않은 폴더에서는 보이지 않아요." }
            ?? "이 파일을 볼 폴더를 둘 이상 골라 주세요. 고르지 않은 폴더에서는 보이지 않아요."
        let now = menu.lines.first { $0.checked && $0.dirs.count < menu.members.count }?.dirs ?? []
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        for (i, name) in menu.names.enumerated() where i != menu.here {
            let b = NSButton(checkboxWithTitle: name, target: self, action: #selector(changed))
            b.state = now.contains(menu.members[i]) ? .on : .off
            b.toolTip = menu.members[i]
            boxes.append((i, b))
            stack.addArrangedSubview(b)
        }
        stack.frame = NSRect(origin: .zero, size: stack.fittingSize)
        alert.accessoryView = stack
        alert.addButton(withTitle: "고른 폴더와만 함께 보기")
        alert.addButton(withTitle: "취소")
        changed()
    }

    /// 고른 폴더들 (지금 폴더까지, 묶인 차례대로)
    var dirs: [String] {
        let on = Set(boxes.filter { $0.button.state == .on }.map { $0.member } + (menu.here.map { [$0] } ?? []))
        return menu.members.indices.filter(on.contains).map { menu.members[$0] }
    }

    /// 둘보다 적으면 '함께'가 아니다: 누를 수 없게 둔다
    @objc private func changed() { alert.buttons.first?.isEnabled = dirs.count >= 2 }
}
