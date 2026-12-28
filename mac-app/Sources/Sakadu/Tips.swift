import AppKit
import Quartz
import SakaduBridge

/// 시작 화면의 기능 카드 ('이런 것도 돼요'): 누르면 그 기능을 바로 해 주고, 다음에 여는 법을 한 줄로 알린다.
/// 무엇을 권할지, 카드의 자리와 그림은 Windows와 함께 쓰는 ui::tips. 여기는 해 주는 일(runTip)과 써 본 기록(tried)이다.
/// 써 본 것은 카드로 했든 평소에 썼든 빠진다: 그 기능이 실제로 일어나는 곳에서 tried를 부른다.
/// 차례는 ui::tips의 Tip::ALL과 같다 (번호로 주고받는다)
nonisolated enum FeatureTip: UInt32, CaseIterable, Sendable {
    /// 칸 나누기
    case split = 0
    /// 훑어보기 (Space)
    case look
    /// 찾기
    case find
    /// 작업 공간
    case space
    /// 맨 위에 고정
    case top
    /// 폴더 묶기
    case link

    /// 카드의 단추 글자
    static let go = String(cString: sakadu_tip_go())

    /// 카드 그림의 한 겹 (0 회색 선, 1 강조 색)을 그 자리에 그린다
    @MainActor func draw(layer: UInt32, in r: NSRect, color: NSColor) {
        var line: Float = 0
        guard let art = sakadu_tip_art(rawValue, layer, &line)?.pointee else { return }
        Icons.draw(Icons.paths(of: art), in: r, color: color, view: CGFloat(art.view), line: CGFloat(line))
    }
}

/// 카드로 열어 볼 폴더들 (시험은 임시 폴더로 바꾼다: 문서·다운로드 폴더를 열면 맥이 허락을 묻는다)
enum TipFolders {
    private static func home(_ names: [String]) -> [String] { names.map { NSHomeDirectory() + "/" + $0 } }
    /// 나란히 열 두 폴더
    static var split = home(["Downloads", "Documents"])
    /// 훑어볼 파일을 찾는 차례
    static var look = home(["Pictures", "Downloads", "Desktop", "Documents"])
    /// 맨 위에 고정해 볼 파일을 찾는 차례
    static var top = home(["Documents", "Downloads", "Desktop"])
}

/// 기능을 해 볼 폴더와 파일 찾기 (뒤에서 부른다: 처음 여는 폴더면 맥이 허락을 묻고, 답할 때까지 기다린다)
nonisolated enum TipFinder {
    /// 해 볼 만한 파일: 숨기지 않은, 이 맥에 있는, 빈 것이 아닌 파일. iCloud에만 있는 것(SF_DATALESS)은 열면 내려받기 시작해 뺀다
    static func usable(_ f: FileItem) -> Bool {
        guard !f.isDir, !f.isHidden, f.size > 0 else { return false }
        var st = stat()
        return lstat(f.path, &st) == 0 && st.st_flags & 0x4000_0000 == 0
    }

    /// 훑어보기로 보일 만한 것 (미리 보기 카드와 같은 종류 규칙): 사진, PDF·글
    private nonisolated enum Look { case photo, page }
    private static func look(_ ext: String) -> Look? {
        switch CardRule.kind(ext: ext) {
        case .image?: .photo
        case .page?, .text?: .page
        default: nil
        }
    }

    /// 차례대로 보아 쓸 파일이 있는 첫 폴더와 그 파일. 훑어보기면 가장 최근의 사진, 없으면 가장 최근의 PDF·글
    /// (사진을 찾아 끝까지 가지 않는다: 맥은 다운로드·데스크탑·문서를 처음 열 때마다 허락을 물어, 한 번 눌렀는데 세 번 묻게 된다. Windows는 묻지 않아 사진부터 다 찾는다)
    static func find(_ tip: FeatureTip, in dirs: [String]) -> (dir: String, name: String)? {
        for dir in dirs {
            guard case .success(let l) = Listing.load(path: dir, showHidden: false, sort: SortOrder(key: .modified, desc: true)) else { continue }
            func first(_ want: Look?) -> FileItem? {
                (0..<l.count).lazy.map { l[$0] }.first { (want == nil || look($0.ext) == want) && usable($0) }
            }
            if let found = tip == .look ? first(.photo) ?? first(.page) : first(nil) { return (dir, found.name) }
        }
        return nil
    }
}

extension MainWindowController {
    /// 그 기능을 써 봤다: 카드에서 빠지고 다음 것이 들어온다
    func tried(_ tip: FeatureTip) {
        guard store.tipTried(tip) else { return }
        panes.refreshStart()
        saveNow()
    }

    /// 카드를 눌렀다: 그 기능을 바로 해 준다
    func runTip(_ tip: FeatureTip) {
        let p = panes.active
        switch tip {
        case .split:
            panes.setLayout(.twoH)
            // 시작 화면인 칸은 파일이 든 폴더를 연다: 두 폴더가 나란히 있어야 옆으로 끌어 볼 수 있다
            for (pane, dir) in zip(panes.panes, TipFolders.split) where pane.tab.isStart { pane.go(dir) }
            panes.active.focus()
            panes.active.toast.show("화면을 둘로 나눴어요 · 다음에는 ⌥⌘2")
        case .find:
            search.open()
            p.toast.show("찾을 이름을 쳐 보세요 · 다음에는 ⌘F")
        case .space:
            newWorkspace(nil)
            panes.active.toast.show("지금 화면을 저장했어요 · 이름을 적어 보세요")
        case .link:
            onLinkSettings?(true, nil)
            // 만들지 않고 닫아도 빠진다: 무엇이고 어디 있는지는 보았고, 안 쓸 사람에게 마지막 한 장이 늘 남지 않게
            tried(.link)
        case .look, .top:
            let t = p.tab, dirs = tip == .look ? TipFolders.look : TipFolders.top
            Task { [weak self, weak p] in
                let at = await Task.detached(priority: .userInitiated) { TipFinder.find(tip, in: dirs) }.value
                // 찾는 사이에 다른 곳으로 갔으면 그만둔다
                guard let self, let p, panes.active === p, p.tab === t, t.isStart else { return }
                guard let at else {
                    p.toast.show(tip == .look ? "볼 파일이 없어요 · 파일을 고르고 Space를 눌러요" : "올려 둘 파일이 없어요 · 파일 우클릭 메뉴에 있어요")
                    return
                }
                p.afterLoad = (t, at.dir, { [weak self, weak p] in
                    // 읽는 사이 다른 칸으로 갔거나 이 칸을 접었으면 그만둔다
                    guard let self, let p, panes.active === p else { return }
                    if tip == .look { Self.lookFromTip(p) } else { Self.topFromTip(p) }
                })
                p.go(at.dir, select: tip == .look ? at.name : nil)
                p.focus()
            }
        }
    }

    /// 골라 둔 파일을 훑어보고, 닫으면 다음에 여는 법을 알린다 (떠 있는 동안에는 판에 가려 보이지 않는다).
    /// 닫혔는지는 판이 보이는지로 안다: endPreviewPanelControl은 판을 다루는 칸이 바뀌는 것이라 닫힘과 다르다
    private static func lookFromTip(_ p: PaneViewController) {
        guard !p.selectedItems.isEmpty else { return }
        p.toggleQuickLook()
        Task { [weak p] in
            var seen = false
            // 2초 안에 뜨지 않았으면 알리지 않는다. 10분 넘게 띄워 두면 그만 본다
            for i in 0..<3000 {
                if QLPreviewPanel.shared().isVisible {
                    seen = true
                } else if seen {
                    p?.toast.show("파일을 고르고 Space를 누르면 다시 보여요")
                    return
                } else if i > 10 {
                    return
                }
                try? await Task.sleep(for: .seconds(0.2))
            }
        }
    }

    /// 맨 아래의 해 볼 만한 파일을 올린다: 자리가 옮겨지는 것이 보이게
    private static func topFromTip(_ p: PaneViewController) {
        guard let l = p.tab.listing, let row = (0..<l.count).last(where: { !l[$0].isTop && l[$0].depth == 0 && TipFinder.usable(l[$0]) }) else { return }
        p.select(rows: [row])
        p.toggleTop()
        // 고정하지 못했으면(가득 참 따위) 까닭을 알린 글을 그대로 둔다
        if p.topState == true { p.toast.show("맨 위에 뒀어요 · ⌃⌘P로 고정하고 풀어요") }
    }
}
