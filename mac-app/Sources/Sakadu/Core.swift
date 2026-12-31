import Foundation
import ImageIO
import SakaduBridge

/// Rust 공용 코드(sakadu)를 부르는 곳. C 연결부(sakadu_bridge.h)는 여기서만 쓴다.

/// 정렬 기준 (pane::OrderKey와 같은 번호). 만든 날짜는 열 머리글에 없고 메뉴로만 고른다: 고르면 날짜 열이 만든 날짜를 보인다
nonisolated enum SortKey: UInt8, CaseIterable {
    case name = 0, modified = 1, kind = 2, size = 3, created = 4

    /// 열 머리글에서 이 기준을 나타내는 자리 (pane::OrderKey::column)
    var column: SortKey { self == .created ? .modified : self }
    /// 정렬 기준 메뉴에 보이는 이름과 차례 (만든 날짜는 수정한 날짜 바로 아래)
    static let menu: [(String, SortKey)] = [("이름", .name), ("수정한 날짜", .modified), ("만든 날짜", .created), ("크기", .size), ("종류", .kind)]
    /// 처음 고를 때의 방향: 날짜·크기는 큰 값부터 (pane::OrderKey::starts_desc)
    var startsDesc: Bool { self == .modified || self == .size || self == .created }
}

/// 분류 방법 (group::GroupKey와 같은 번호)
nonisolated enum GroupKey: UInt8, CaseIterable {
    case none = 0, name = 1, modified = 2, kind = 3, size = 4, created = 5

    /// 분류 방법 메뉴에 보이는 이름과 차례 (정렬 기준 메뉴와 같은 말, 맨 앞에 없음)
    static let menu: [(String, GroupKey)] = [("없음", .none), ("이름", .name), ("수정한 날짜", .modified), ("만든 날짜", .created), ("크기", .size), ("종류", .kind)]
}

/// 목록의 순서 (pane::Arrange): 정렬 기준과 방향, 분류 방법. 순서의 규칙은 공용 코드(pane::order)에 있다
nonisolated struct SortOrder: Equatable, Sendable {
    var key: SortKey = .name
    var desc = false
    var group: GroupKey = .none

    /// 세션 파일의 정렬 값 (pane::Arrange::code): 아래 네 비트는 정렬 기준, 위 네 비트는 분류 방법
    var code: UInt8 { key.rawValue | group.rawValue << 4 }

    init(key: SortKey = .name, desc: Bool = false, group: GroupKey = .none) {
        (self.key, self.desc, self.group) = (key, desc, group)
    }

    /// 모르는 값은 이름순, 분류 없음 (pane::Arrange::from_code)
    init(code: UInt8, desc: Bool) {
        self.init(key: SortKey(rawValue: code & 15) ?? .name, desc: desc, group: GroupKey(rawValue: code >> 4) ?? .none)
    }
}

/// 분류 묶음 하나: 목록에서 start부터 count개, 머리글 (group::Section)
nonisolated struct ListSection: Equatable, Sendable {
    let start: Int
    let count: Int
    let label: String
}

/// 폴더 항목 하나 (보일 때 그 자리에서 만든다)
nonisolated struct FileItem {
    let name: String
    let path: String
    let size: UInt64
    let modified: Date?
    /// 만든 때. 모르면 nil (압축 파일 안)
    var created: Date? = nil
    /// 이 폴더에서 맨 위에 고정한 항목
    var isTop = false
    let isDir: Bool
    let isHidden: Bool
    /// 파일 번호 (inode). 파일 작업이 실행 직전에 그 항목인지 다시 본다. 모르면 0
    let fileID: UInt64
    var depth = 0
    var expanded = false
    var selectionKey: String { depth == 0 ? name : path }

    var ext: String { (name as NSString).pathExtension.lowercased() }
    /// 폴더처럼 생겼지만 파일 하나로 다루는 것 (.app 등). 확장자로만 판단한다 (디스크에 묻지 않는다)
    var isPackage: Bool { isDir && Kinds.isPackageExt(ext) }
    /// 안으로 들어가는 폴더
    var isFolder: Bool { isDir && !isPackage }
    var url: URL { URL(fileURLWithPath: path, isDirectory: isDir) }
}

nonisolated struct CoreError: Error, Sendable {
    let message: String
}

/// 한 폴더를 읽은 결과. 항목은 Rust 메모리에 있고, 여기서는 빌려 읽기만 한다.
/// 만든 뒤에는 메인 줄에서만 다룬다 (다시 정렬은 메인 줄에서).
nonisolated final class Listing: @unchecked Sendable {
    let path: String
    /// 압축 파일 안을 읽었으면 그 압축 파일 (안은 읽기만 한다)
    let archive: String?
    private let raw: OpaquePointer
    private var base: UnsafePointer<SakaduEntry>?
    private(set) var count = 0
    /// 분류 묶음 (분류를 끄면 비어 있다). 고정한 항목들은 '고정됨' 한 묶음
    private(set) var sections: [ListSection] = []

    private init(raw: OpaquePointer, path: String, archive: String?) {
        self.raw = raw
        self.path = path
        self.archive = archive
        borrow()
    }

    /// 늘어놓은 뒤에 항목 배열과 묶음을 다시 빌린다
    private func borrow() {
        base = sakadu_listing_entries(raw)
        count = sakadu_listing_count(raw)
        sections = (0..<sakadu_listing_section_count(raw)).compactMap { i in
            var (start, len) = (0, 0)
            guard let label = sakadu_listing_section(raw, i, &start, &len) else { return nil }
            return ListSection(start: start, count: len, label: String(cString: label))
        }
    }

    deinit { sakadu_listing_free(raw) }

    /// 폴더를 읽는다 (압축 파일 자체나 그 안이면 압축 파일 안). 네트워크 폴더면 오래 걸릴 수 있어 메인 줄이 아닌 곳에서 부른다
    static func load(path: String, showHidden: Bool, sort: SortOrder) -> Result<Listing, CoreError> {
        var err: UnsafeMutablePointer<CChar>?
        guard let raw = sakadu_list_dir(path, showHidden, sort.code, sort.desc, &err) else {
            let msg = err.map { String(cString: $0) } ?? "폴더를 읽지 못했어요"
            sakadu_string_free(err)
            return .failure(CoreError(message: msg))
        }
        return .success(Listing(raw: raw, path: path, archive: Archive.of(path)))
    }

    /// Link의 파일을 묶인 폴더 member에서 본 목록 (#168): 그 폴더가 함께 보는 좁힌 파일을 섞는다 (이름표는 tag). 뒷줄에서 부른다
    static func loadLink(_ link: FolderLink, member: String, showHidden: Bool, sort: SortOrder) -> Result<Listing, CoreError> {
        fromLink(path: link.path) { sakadu_link_listing(link.id, member, showHidden, sort.code, sort.desc, &$0) }
    }

    /// Link에 묶인 폴더 member의 목록 (Link 폴더를 열었을 때 그 아래에 보인다). 심볼릭 링크로 바뀐 폴더는 읽지 않는다. 뒷줄에서 부른다
    static func loadMember(_ member: String, of link: FolderLink, showHidden: Bool, sort: SortOrder) -> Result<Listing, CoreError> {
        fromLink(path: member) { sakadu_link_member_listing(link.id, member, showHidden, sort.code, sort.desc, &$0) }
    }

    private static func fromLink(path: String, _ read: (inout UnsafeMutablePointer<CChar>?) -> OpaquePointer?) -> Result<Listing, CoreError> {
        var err: UnsafeMutablePointer<CChar>?
        defer { sakadu_string_free(err) }
        guard let raw = read(&err) else {
            return .failure(CoreError(message: err.map { String(cString: $0) } ?? "폴더를 읽지 못했어요"))
        }
        return .success(Listing(raw: raw, path: path, archive: nil))
    }

    /// i번째 줄의 이름표: 몇 폴더에서만 보이는 Link 파일이면 누구와 함께 보는지 ("봄과")
    func tag(at i: Int) -> String? { sakadu_listing_tag(raw, i).map { String(cString: $0) } }

    /// 섞은 범위 폴더들 (폴더 감시에 넣는다)
    var parts: [String] {
        var out: [String] = []
        while let p = sakadu_listing_part(raw, out.count) { out.append(String(cString: p)) }
        return out
    }

    /// 펼친 곳만 부모부터 읽는다. 새 목록에서 사라졌거나 패키지가 된 폴더는 따라가지 않는다.
    /// 읽는 줄에서만 실행하고, 끝난 묶음 하나를 화면에 넘긴다.
    private(set) var opened: Set<String> = []
    private(set) var treeError: String?

    func loadBranches(_ paths: Set<String>, showHidden: Bool, sort: SortOrder, watch: FolderWatch?) {
        guard archive == nil, !paths.isEmpty else { return }
        var pending = [self]
        while let parent = pending.popLast() {
            let folders = (0..<parent.count).compactMap { i -> FileItem? in
                guard let base = parent.base, base[i].flags & SAKADU_ENTRY_DIR != 0 else { return nil }
                let item = parent[i]
                return paths.contains(item.path) && item.isFolder ? item : nil
            }
            for item in folders where !opened.contains(item.path) {
                watch?.wait(item.path)
                switch Listing.load(path: item.path, showHidden: showHidden, sort: sort) {
                case .success(let children):
                    guard children.archive == nil, sakadu_listing_expand(raw, item.path, children.raw, sort.code, sort.desc) else { continue }
                    borrow()
                    opened.insert(item.path)
                    pending.append(children)
                case .failure(let error):
                    treeError = "\(item.name) · \(error.message)"
                }
            }
        }
    }

    func resort(_ sort: SortOrder) {
        sakadu_listing_sort(raw, sort.code, sort.desc)
        borrow()
    }

    /// 걸러 보기: 이름에 text가 든 것만 남긴다 (빈 글자면 푼다). 규칙은 공용 코드 (대소문자·풀린 한글을 가리지 않는다)
    func filter(_ text: String, _ sort: SortOrder) {
        sakadu_listing_filter(raw, text, sort.code, sort.desc)
        borrow()
    }

    /// 거르기 전의 항목 수
    var total: Int { sakadu_listing_total(raw) }

    /// 사이드바 폴더 트리가 이 폴더의 하위 폴더를 읽어 두었으면 이 목록으로 고친다 (숨겨 뺀 폴더도 함께 본다). 바뀌었으면 true
    func observe(_ tree: OpaquePointer) -> Bool { sakadu_tree_observe(tree, raw) }

    /// 숨김이라 목록에서 뺀 항목 수 (숨김 항목 보기를 켜고 읽었으면 0)
    var hiddenCount: Int { sakadu_listing_hidden(raw) }

    /// 이 폴더의 '맨 위에 고정'을 다시 읽고 다시 늘어놓는다 (고정이 바뀐 뒤 같은 폴더를 보이는 목록마다)
    func retop(_ sort: SortOrder) {
        sakadu_listing_retop(raw, sort.code, sort.desc)
        borrow()
    }

    /// 목록 맨 위의 고정한 줄들(높이 band)이 스크롤해도 목록 위에 남을지 (listHeight: 목록 높이. 절반을 넘으면 함께 스크롤한다. Windows와 같은 규칙)
    static func pinBandFreezes(_ band: CGFloat, listHeight: CGFloat) -> Bool {
        sakadu_pin_band_freezes(Float(band), Float(listHeight))
    }

    /// 트리 보기에서 목록 위에 붙은 폴더 줄 하나 (#225). 자리는 목록이 보이는 위 끝(열 머리 아래)에서 잰다
    nonisolated struct StuckRow: Sendable {
        let row: Int
        /// 줄의 위 끝. 밀려나는 중이면 seenTop보다 위다
        let top: CGFloat
        /// 그 가운데 보이는 부분
        let seenTop, seenBottom: CGFloat
    }

    /// 붙은 폴더 줄을 셈할 때 쓰는 높이: 줄, 분류 머리글, 목록이 보이는 높이
    nonisolated struct RowHeights: Sendable {
        let row, head, list: CGFloat
    }

    /// 트리 보기에서 scroll만큼 내렸을 때 목록 위에 붙는 폴더 줄들 (위에서부터. Windows와 같은 규칙)
    func stuckRows(_ h: RowHeights, scroll: CGFloat) -> [StuckRow] {
        var out = [SakaduStuckRow](repeating: SakaduStuckRow(), count: Int(SAKADU_STUCK_MAX))
        let n = sakadu_listing_stuck(raw, Float(h.row), Float(h.head), Float(h.list), Float(scroll), &out, out.count)
        return out.prefix(n).map { StuckRow(row: $0.row, top: CGFloat($0.top), seenTop: CGFloat($0.seen_top), seenBottom: CGFloat($0.seen_bottom)) }
    }

    /// 그 줄로 스크롤할 때 위에 비워 둘 높이 (그 줄이 든 폴더들이 거기에 붙는다)
    func stuckRoom(_ h: RowHeights, row: Int) -> CGFloat {
        CGFloat(sakadu_listing_stuck_room(raw, row, Float(h.row), Float(h.head), Float(h.list)))
    }

    /// 붙은 폴더 줄이 가릴 수 있는 가장 큰 높이 (한 화면 넘길 때 이만큼 덜 넘긴다)
    func stuckMax(_ h: RowHeights) -> CGFloat {
        CGFloat(sakadu_listing_stuck_max(raw, Float(h.row), Float(h.head), Float(h.list)))
    }

    /// 이 목록의 항목 paths(전체 경로)를 맨 위에 고정하거나 푼다 (바로 저장한다). 바뀌었는지, 알릴 말, 하지 못했는지.
    /// 보는 폴더의 항목은 그 폴더에, 트리 보기에서 펼친 폴더의 하위 항목은 그 폴더에 적는다 (#180, Windows와 같다).
    /// 목록은 그대로다: 바뀌었으면 그 폴더를 보이는 목록마다(shows) retop을 부른다
    func setTops(paths: [String], on: Bool) -> (changed: Bool, note: String?, failed: Bool) {
        let copies = paths.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        var ptrs: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
        var note: UnsafeMutablePointer<CChar>?
        var failed = false
        let changed = sakadu_tops_change(raw, &ptrs, ptrs.count, on, &note, &failed)
        defer { sakadu_string_free(note) }
        return (changed, note.map { String(cString: $0) }, failed)
    }

    /// 이 목록이 폴더 dir을 보이고 있는지: 보는 폴더이거나 트리 보기에서 펼쳐 둔 폴더 (그 폴더의 고정이 바뀌면 retop을 부른다)
    func shows(dir: String) -> Bool { sakadu_listing_shows_dir(raw, dir) }

    /// 맨 앞에 모인 고정한 항목 수 (고정한 것은 늘 보이는 목록 맨 앞에 모인다: pane::order)
    var leadingTops: Int {
        guard let base else { return 0 }
        var n = 0
        while n < count, base[n].flags & SAKADU_ENTRY_TOP != 0 || base[n].depth > 0 { n += 1 }
        return n
    }

    func name(at i: Int) -> String {
        guard let base, i >= 0, i < count else { return "" }
        return String(cString: base[i].name)
    }

    subscript(i: Int) -> FileItem {
        let e = base![i]
        let name = String(cString: e.name)
        let dir = e.flags & SAKADU_ENTRY_DIR != 0
        return FileItem(
            name: name,
            path: e.target.map { String(cString: $0) } ?? (path as NSString).appendingPathComponent(name),
            size: e.size,
            modified: e.modified == 0 ? nil : Date(timeIntervalSince1970: TimeInterval(e.modified)),
            created: e.created == 0 ? nil : Date(timeIntervalSince1970: TimeInterval(e.created)),
            isTop: e.flags & SAKADU_ENTRY_TOP != 0,
            isDir: dir,
            isHidden: e.flags & SAKADU_ENTRY_HIDDEN != 0,
            fileID: e.file_id, depth: Int(e.depth), expanded: e.expanded
        )
    }

    /// 루트는 이름, 하위 항목은 전체 경로로 고른다. 서로 다른 폴더의 같은 이름이 섞이지 않는다.
    func key(at i: Int) -> String {
        if let base, i >= 0, i < count, let target = base[i].target { return String(cString: target) }
        return name(at: i)
    }

    func index(of name: String) -> Int? {
        (0..<count).first { key(at: $0) == name }
    }
}

/// 압축 파일 (Rust: sakadu::archive_mac). 안은 폴더처럼 읽고, 파일을 열거나 복사하려면 임시 폴더에 꺼낸다
nonisolated enum Archive {
    /// 압축 파일 안의 알림 (공용 코드의 말)
    static var readOnly: String { String(cString: sakadu_archive_note(0)) }
    static var extracting: String { String(cString: sakadu_archive_note(1)) }
    static var noLook: String { String(cString: sakadu_archive_note(2)) }
    static var cancelled: String { String(cString: sakadu_archive_note(3)) }

    /// 지금 꺼내는 것과 기다리는 꺼내기를 모두 그만두게 한다 (Esc)
    static func cancel() { sakadu_archive_cancel() }
    /// 그만두라는 표시를 내린다 (맡긴 꺼내기가 다 끝났을 때)
    static func resetCancel() { sakadu_archive_reset_cancel() }
    /// 앞서 끈 사카두가 남긴 꺼낸 폴더를 치운다 (하루 지난 것만). 디스크를 본다: 뒷줄에서 부른다
    static func cleanOld() { sakadu_archive_clean_old() }

    /// 경로가 압축 파일 자체나 그 안이면 그 압축 파일
    static func of(_ path: String) -> String? {
        guard let s = sakadu_archive_of(path) else { return nil }
        defer { sakadu_string_free(s) }
        return String(cString: s)
    }

    /// 이름이 압축 파일의 것인지 (확장자만 본다: 메뉴를 만들 때 디스크를 읽지 않는다)
    static func isName(_ name: String) -> Bool { sakadu_archive_name(name) }

    /// 열 때 폴더처럼 들어갈 압축 파일인지. 파일을 읽는다: 뒷줄에서 부른다
    static func enterable(_ path: String) -> Bool { sakadu_archive_enterable(path) }

    /// 압축 파일 안의 항목들(전체 경로)을 새 임시 폴더에 꺼낸다. 꺼낸 경로들 (같은 차례). 오래 걸릴 수 있다: 뒷줄에서 부른다
    static func extract(_ archive: String, paths: [String]) -> Result<[String], CoreError> {
        let copies = paths.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        var ptrs: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
        var err: UnsafeMutablePointer<CChar>?
        let rows = ptrs.withUnsafeMutableBufferPointer { sakadu_archive_extract(archive, UnsafePointer($0.baseAddress), $0.count, &err) }
        guard let rows else {
            let msg = err.map { String(cString: $0) } ?? "압축 파일에서 꺼내지 못했어요"
            sakadu_string_free(err)
            return .failure(CoreError(message: msg))
        }
        defer { sakadu_rows_free(rows) }
        let n = sakadu_rows_count(rows)
        guard n > 0, let items = sakadu_rows_items(rows) else { return .success([]) }
        return .success((0..<n).map { String(cString: items[$0].path) })
    }
}

/// 사이드바 한 줄 (즐겨찾기, 고정한 곳)
struct SideItem: Equatable {
    var name: String
    var path: String
    var isDir: Bool
    var isGroup = false
    var collapsed = false
}

struct WorkspaceInfo {
    var name: String
    var color: String
    var pins: [SideItem]
    /// 고른 아이콘 (설정 폴더에 넣어 둔 PNG 사본의 경로). nil이면 기본 그림
    var icon: String? = nil
    /// 고른 기본 아이콘의 이름 (공용 코드의 목록에 있는 것). nil이면 고르지 않았다
    var builtin: String? = nil
}

/// 고를 수 있는 기본 아이콘 하나 (Windows와 같은 목록): 파일에 적는 이름, 보이는 이름, 여기서 새 묶음이 시작하는지
struct BuiltinIcon: Equatable {
    var id: String
    var name: String
    var groupStart: Bool
}

/// 칸의 정렬과 보기 (세션의 정렬 값과 보기 번호). 트리는 보기 번호 6 (Windows의 ViewMode::Tree): 맥에서는 목록 단계에 트리를 켠 것.
/// 기본 보기 (#177)도 이 꼴이다
struct PaneLook: Equatable {
    var sort = SortOrder()
    var stop: ViewStop = .list
    var tree = false

    /// 트리 보기의 저장 번호 (pane::ViewMode::Tree)
    static let treeCode: UInt8 = 6

    /// 저장 형식의 보기 번호: 아이콘 단계에서는 트리를 그리지 않으니 그 단계의 번호
    var savedView: UInt8 { tree && !stop.isIcons ? Self.treeCode : stop.saved }

    init(sort: SortOrder = SortOrder(), stop: ViewStop = .list, tree: Bool = false) {
        (self.sort, self.stop, self.tree) = (sort, stop, tree)
    }

    /// 저장된 값에서: 트리(6)는 목록 단계에 트리를 켠 것
    init(sort: SortOrder, savedView: UInt8) {
        let tree = savedView == Self.treeCode
        self.init(sort: sort, stop: tree ? .list : ViewStop(saved: savedView), tree: tree)
    }
}

/// 칸 하나의 저장된 모습: 탭 경로들과 지금 탭, 정렬, 보기 단계, 트리 (저장 형식은 칸마다 하나씩이라 지금 탭의 것을 적는다)
struct PaneScreen: Equatable {
    var tabs: [String]
    var active: Int
    var sort = SortOrder()
    var stop: ViewStop = .list
    var tree = false
    /// 목록 보기의 열 너비. nil이면 고친 적이 없다 (기본 너비)
    var cols: ColWidths? = nil
}

/// 목록 보기의 열 너비 (이름 열은 남는 자리를 모두 쓴다)
struct ColWidths: Equatable {
    var date = Tok.dateColW
    var kind = Tok.kindColW
    var size = Tok.sizeColW

    /// 이름 열에 이만큼은 남아야 한다: 종류 열까지 보일 때(시안: 기본 너비에서 칸이 560보다 좁으면 종류를 숨긴다)와 그보다 줄였을 때
    static let nameWide: CGFloat = 212
    static let nameNarrow: CGFloat = 160
    /// 이름 열이 이보다 좁아지지 않는다 (열을 다 숨겨도)
    static let nameMin: CGFloat = 120

    /// 좁은 칸에서 숨길 열: 이름 열에 남는 너비가 모자라면 종류 → 크기 → 날짜 차례로 숨긴다
    func hidden(avail: CGFloat) -> Set<String> {
        if avail - (date + size + kind) >= Self.nameWide { return [] }
        if avail - (date + size) >= Self.nameNarrow { return ["kind"] }
        if avail - date >= Self.nameNarrow { return ["kind", "size"] }
        return ["kind", "size", "date"]
    }
}

/// 작업 공간이 따라가는 화면: 화면 나누기, 지금 칸, 숨김 항목 보기, 칸들 (접어 둔 칸도 든다)
struct ScreenState: Equatable {
    var layout: PaneLayout
    var active: Int
    var showHidden: Bool
    var panes: [PaneScreen]
    /// 칸 사이 나눔 자리 (0~1의 비율: x는 세로 줄, y는 가로 줄. 세 칸은 오른쪽 위아래를 나누는 줄). nil이면 있던 자리를 둔다
    var split: SplitSpot? = nil
    /// 미리 보기 창 (⌥P): 열려 있는지와 고정한 파일. nil이면 있던 값을 둔다
    var preview: PreviewSpot? = nil
}

/// 미리 보기 창의 저장 값 (세션의 preview·pin과 같다. Windows와 같은 자리)
struct PreviewSpot: Equatable {
    var on: Bool
    var pin: String?
}

/// 칸 사이 나눔 자리 (세션 형식의 split과 같은 두 비율)
struct SplitSpot: Equatable {
    var x: CGFloat
    var y: CGFloat

    /// 칸이 같은 크기일 때의 자리 (세 칸도 반반: 왼쪽 하나, 오른쪽 위아래. Windows와 같다)
    static func even(_ layout: PaneLayout) -> SplitSpot { SplitSpot(x: 0.5, y: 0.5) }
    /// 끌 수 있는 범위 (공용 코드의 SPLIT_RANGE와 같다)
    static let range: ClosedRange<CGFloat> = 0.15...0.85

    /// 반 픽셀쯤의 차이는 같은 자리로 본다 (창 크기에 따라 줄이 픽셀에 맞춰진다)
    static func == (a: SplitSpot, b: SplitSpot) -> Bool { abs(a.x - b.x) < 0.004 && abs(a.y - b.y) < 0.004 }
}

/// 작업 공간 목록 (workspaces.txt + session.txt). 앱이 켜 있는 동안 하나를 들고, 화면이 바뀌면 지금 공간에 적어 저장한다.
/// 규칙(이름, 색, 어느 화면으로 여는지)은 Rust 공용 코드가 정한다
final class WorkspaceStore {
    // 메인 줄에서만 쓴다. 푸는 것(deinit)만 줄을 가리지 않는다
    private nonisolated(unsafe) let raw: OpaquePointer?

    init() { raw = sakadu_workspaces_load() }

    deinit { sakadu_workspaces_free(raw) }

    /// 확인용: 설정 폴더를 임시 폴더로 돌린다 (자체 시험이 사용자의 설정 파일을 읽거나 쓰지 않게)
    static func useTestingFolder(_ dir: String) { sakadu_config_dir_testing(dir) }

    var count: Int { sakadu_workspaces_count(raw) }

    /// 지금 공간 번호 (하나도 없으면 0)
    var current: Int { max(0, Int(sakadu_workspaces_current(raw))) }

    var list: [WorkspaceInfo] {
        (0..<count).map { i in
            var pins: [SideItem] = []
            if let r = sakadu_workspace_pins(raw, i) {
                pins = Core.rows(r)
                sakadu_rows_free(r)
            }
            return WorkspaceInfo(name: sakadu_workspace_name(raw, i).map { String(cString: $0) } ?? "",
                                 color: sakadu_workspace_color(raw, i).map { String(cString: $0) } ?? "", pins: pins, icon: icon(i), builtin: builtinIcon(i))
        }
    }

    /// i번 공간에 적힌 화면 (없는 번호거나 칸이 하나도 적히지 않았으면 nil)
    func screen(_ i: Int) -> ScreenState? {
        guard i >= 0, i < count else { return nil }
        var panes: [PaneScreen] = []
        for p in 0..<sakadu_workspace_pane_count(raw, i) {
            var active = 0, key: UInt8 = 0, desc = false, view: UInt8 = 0
            guard let r = sakadu_workspace_pane(raw, i, p, &active, &key, &desc, &view) else { continue }
            let tabs = Core.rows(r).map(\.path)
            sakadu_rows_free(r)
            // 열 너비: 고친 적이 있을 때만 (날짜의 0은 Windows의 '알아서': 맥의 기본 너비로)
            var c = [Float](repeating: 0, count: 3)
            let cols = sakadu_workspace_pane_cols(raw, i, p, &c) ? ColWidths(date: c[0] > 0 ? CGFloat(c[0]) : Tok.dateColW, kind: CGFloat(c[1]), size: CGFloat(c[2])) : nil
            let look = PaneLook(sort: SortOrder(code: key, desc: desc), savedView: view)
            panes.append(PaneScreen(tabs: tabs, active: active, sort: look.sort, stop: look.stop, tree: look.tree, cols: cols))
        }
        guard !panes.isEmpty else { return nil }
        var x: Float = 0.5, y: Float = 0.5
        let split = sakadu_workspace_split(raw, i, &x, &y) ? SplitSpot(x: CGFloat(x), y: CGFloat(y)) : nil
        var on = false
        let pin = sakadu_workspace_preview(raw, i, &on).map { c in defer { sakadu_string_free(c) }; return String(cString: c) }
        return ScreenState(layout: PaneLayout(saved: sakadu_workspace_layout(raw, i)), active: sakadu_workspace_active_pane(raw, i),
                           showHidden: sakadu_workspace_hidden(raw, i), panes: panes, split: split, preview: PreviewSpot(on: on, pin: pin))
    }

    /// 지금 공간에 지금 화면을 적는다 (파일에는 쓰지 않는다). 공간이 하나도 없으면 '기본'이 생긴다
    func follow(_ s: ScreenState) {
        guard let screen = sakadu_screen_new(s.layout.saved, s.active, s.showHidden) else { return }
        defer { sakadu_screen_free(screen) }
        for p in s.panes {
            let c = p.tabs.map { strdup($0) }
            defer { c.forEach { free($0) } }
            var ptrs = c.map { UnsafePointer<CChar>($0) }
            sakadu_screen_pane(screen, &ptrs, ptrs.count, p.active, p.sort.code, p.sort.desc, PaneLook(sort: p.sort, stop: p.stop, tree: p.tree).savedView)
            // 날짜 너비 140은 형식에서 '알아서'라는 뜻이라, 꼭 그 값이면 1을 뺀다 (고친 너비가 기본으로 돌아가지 않게)
            if let c = p.cols { sakadu_screen_cols(screen, Float(c.date.rounded() == 140 ? 139 : c.date), Float(c.kind), Float(c.size)) }
        }
        if let split = s.split { sakadu_screen_split(screen, Float(split.x), Float(split.y)) }
        if let p = s.preview { sakadu_screen_preview(screen, p.on, p.pin) }
        sakadu_workspaces_follow(raw, screen)
    }

    /// i번 공간의 고른 아이콘 (넣어 둔 PNG 사본의 경로). 없으면 nil
    func icon(_ i: Int) -> String? {
        guard i >= 0, let c = sakadu_workspace_icon(raw, i) else { return nil }
        defer { sakadu_string_free(c) }
        return String(cString: c)
    }

    /// i번 공간의 아이콘을 그 PNG 파일로 바꾼다 (사본을 설정 폴더에 넣는다). 넣지 못했으면 알릴 말
    func setIcon(_ i: Int, from path: String) -> String? {
        guard i >= 0 else { return "아이콘을 바꾸지 못했어요." }
        var err: UnsafeMutablePointer<CChar>?
        // 그림이 실제로 풀리는지는 맥의 그림 풀기로 본다
        let ok = sakadu_workspaces_set_icon(raw, i, path, { p in
            guard let p, let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: String(cString: p)) as CFURL, nil) else { return false }
            return CGImageSourceCreateImageAtIndex(src, 0, nil) != nil
        }, &err)
        defer { sakadu_string_free(err) }
        return ok ? nil : err.map { String(cString: $0) } ?? "아이콘을 바꾸지 못했어요."
    }

    /// i번 공간을 기본 그림으로 되돌린다. 바뀌었으면 true
    func resetIcon(_ i: Int) -> Bool { i >= 0 && sakadu_workspaces_reset_icon(raw, i) }

    /// i번 공간이 고른 기본 아이콘의 이름 (고르지 않았으면 nil)
    func builtinIcon(_ i: Int) -> String? {
        guard i >= 0, let c = sakadu_workspace_builtin_icon(raw, i) else { return nil }
        defer { sakadu_string_free(c) }
        return String(cString: c)
    }

    /// i번 공간의 아이콘을 기본 아이콘으로 바꾼다. 바꿨으면 true (모르는 이름이거나 이미 그 아이콘이면 false)
    func setBuiltinIcon(_ i: Int, _ id: String) -> Bool { i >= 0 && sakadu_workspaces_set_builtin_icon(raw, i, id) }

    /// 고를 수 있는 기본 아이콘들 (공용 코드가 정한 차례)
    static let builtinIcons: [BuiltinIcon] = {
        var all: [BuiltinIcon] = []
        while true {
            var name: UnsafeMutablePointer<CChar>?
            var start = false
            guard let id = sakadu_builtin_icon(all.count, &name, &start) else { break }
            all.append(BuiltinIcon(id: String(cString: id), name: name.map { String(cString: $0) } ?? "", groupStart: start))
            sakadu_string_free(id)
            sakadu_string_free(name)
        }
        return all
    }()

    /// 고를 수 있는 색 이름들 (공용 코드가 정한 순서)
    static var colorChoices: [String] {
        (0...).lazy.map { sakadu_workspace_color_choice($0) }.prefix { $0 != nil }.map { String(cString: $0!) }
    }

    /// i번 공간의 색을 고른다 (빈 글자면 강조 색을 따른다). 바꿨으면 true
    func setColor(_ i: Int, to color: String) -> Bool { i >= 0 && sakadu_workspaces_set_color(raw, i, color) }

    /// 공간 from을 자리 to로 옮긴다 (to는 옮긴 뒤의 자리). 옮겼으면 true
    func move(_ from: Int, to: Int) -> Bool { from >= 0 && to >= 0 && sakadu_workspaces_move(raw, from, to) }

    /// i번 공간으로 바꾼다 (지금 화면은 먼저 follow로 적어 둔다). 바꿨으면 true
    func switchTo(_ i: Int) -> Bool { i >= 0 && sakadu_workspaces_switch(raw, i) }

    /// 지금 화면으로 새 공간을 만들어 그리로 옮긴다. 그 공간의 번호
    @discardableResult
    func add(title: String) -> Int { Int(sakadu_workspaces_add(raw, title)) }

    /// 지금 공간의 고정을 켜고 끈다: 모두 이미 고정돼 있으면 풀고, 아니면 고정한다. 고정했으면 true, 풀었으면 false, 한 일이 없으면 nil
    func togglePins(_ items: [(path: String, isDir: Bool)]) -> Bool? {
        let c = items.map { strdup($0.path) }
        defer { c.forEach { free($0) } }
        var ptrs = c.map { UnsafePointer<CChar>($0) }
        var dirs = items.map(\.isDir)
        let r = sakadu_workspaces_toggle_pins(raw, &ptrs, &dirs, items.count)
        return r < 0 ? nil : r == 1
    }

    /// 사이드바 설정 (세션 파일의 것, Windows와 같은 값). 저장할 때 세션 파일에 적힌다
    enum Side: UInt32 {
        /// 폴더 줄을 누르면 새 탭에서 연다 (끄면 지금 탭)
        case newTab = 0
        /// 그 폴더가 이미 열려 있으면 새로 열지 않고 그 탭으로 간다
        case reuseTab = 1
        /// 즐겨찾기·위치를 고정한 곳보다 위에 둔다
        case commonFirst = 2
        /// 미리 볼 수 있는 파일을 고르면 미리 보기 카드를 띄운다 (세션의 autopreview)
        case card = 3
        /// 새 탭 시작 화면에 최근 위치를 보이고 다녀간 폴더를 적는다 (세션의 startrecent. Windows #167)
        case startRecent = 4
        case treeFollow = 5
        /// 칸 아래에 Link 구역을 보인다 (세션의 linkzones. Windows #168, 보기 › Link 함께 보기)
        case linkZones = 6
        /// 자세히(목록) 보기에서 칸이 좁으면 열을 숨기지 않고 옆으로 밀어 본다 (세션의 widecols. Windows 설정 › 화면 › 좁은 칸)
        case wideCols = 7
        /// 사이드바의 Link 구역을 접었다 (세션의 fold=links. Windows #168)
        case linksFolded = 8
        /// 시작 화면에 기능 카드를 보인다 (세션의 tips. Windows와 같다)
        case tips = 9
    }

    /// 시작 화면에 권할 기능: 아직 써 보지 않은 것 (세션의 tried). 카드를 껐으면 없다
    var tips: [FeatureTip] {
        var out = [UInt32](repeating: 0, count: FeatureTip.allCases.count)
        let n = sakadu_workspaces_tips(raw, &out, out.count)
        return out.prefix(n).compactMap(FeatureTip.init(rawValue:))
    }
    /// 써 봤다고 적는다. 처음이면 true
    func tipTried(_ tip: FeatureTip) -> Bool { sakadu_workspaces_tip_tried(raw, tip.rawValue) }
    /// 켤 때: 이미 쓰고 있는 기능(칸 나누기, 둘 이상의 공간, 맨 위에 고정)은 써 봤다고 적는다
    func inferTips() { _ = sakadu_workspaces_tips_infer(raw) }

    /// 고르는 화면 설정 (세션 파일의 것, Windows와 같은 값): 테마(0 시스템, 1 밝게, 2 어둡게), 날짜 꼴(0 오늘·어제 꼴, 1 2026-11-03 09:12 꼴)
    enum Look: UInt32 {
        case theme = 0
        case dates = 1
        /// Workspace 보기 (0 레일, 1 목록, 2 회전판. SpaceView)
        case spaces = 2
        /// 레일을 둘 창의 변 (0 왼쪽, 1 오른쪽, 2 위, 3 아래. RailEdge)
        case rail = 3
    }

    /// i번 공간의 한 줄 요약 ("두 칸 · 리뉴얼". Windows의 목록 메뉴와 같은 말)
    func summary(_ i: Int) -> String {
        guard i >= 0, let s = sakadu_workspace_summary(raw, i) else { return "" }
        defer { sakadu_string_free(s) }
        return String(cString: s)
    }
    /// 기본 보기 (#177, 세션의 defsort·defview. Windows와 같은 값): 새 Workspace와 저장된 값이 없는 칸이 쓰고, '모든 칸에 적용'이 건다
    var defaultView: PaneLook {
        var key: UInt8 = 0, desc = false, view: UInt8 = 0
        sakadu_workspaces_default_view(raw, &key, &desc, &view)
        return PaneLook(sort: SortOrder(code: key, desc: desc), savedView: view)
    }
    /// 기본 보기를 바꾼다 (칸들은 그대로). 바뀌었으면 true
    @discardableResult
    func setDefaultView(_ l: PaneLook) -> Bool { sakadu_workspaces_set_default_view(raw, l.sort.code, l.sort.desc, l.savedView) }
    /// 모든 Workspace에 저장된 칸에 그 보기를 건다 (탭·열 너비는 그대로). 바뀐 칸의 수
    @discardableResult
    func applyView(_ l: PaneLook) -> Int { sakadu_workspaces_apply_view(raw, l.sort.code, l.sort.desc, l.savedView) }

    func look(_ which: Look) -> Int { Int(sakadu_workspaces_look(raw, which.rawValue)) }
    /// 바뀌었으면 true
    @discardableResult
    func setLook(_ which: Look, _ value: Int) -> Bool { sakadu_workspaces_set_look(raw, which.rawValue, UInt32(max(0, value))) }
    /// 설정의 강조 색 키 (세션의 accent, Windows와 같은 값. 없으면 "blue"): 색을 고르지 않은 작업 공간의 강조 색
    var accent: String {
        guard let s = sakadu_workspaces_accent(raw) else { return "blue" }
        defer { sakadu_string_free(s) }
        return String(cString: s)
    }

    /// 설정의 글꼴 (세션의 font, Windows와 같은 자리): 글꼴 무리 이름, 빈 글자면 기본(맥 시스템 글꼴)
    var font: String {
        guard let s = sakadu_workspaces_font(raw) else { return "" }
        defer { sakadu_string_free(s) }
        return String(cString: s)
    }

    /// 바뀌었으면 true (빈 글자는 기본 글꼴)
    func setFont(_ name: String) -> Bool { sakadu_workspaces_set_font(raw, name) }

    /// 사이드바의 늘 보일 곳 (세션의 places, Windows와 같은 값): 이름(desktop·downloads·documents·pictures·music·videos)이나 디스크 경로
    var places: [String] {
        guard let s = sakadu_workspaces_places(raw) else { return [] }
        defer { sakadu_string_free(s) }
        return String(cString: s).split(separator: "\n").map(String.init)
    }

    func setPlaces(_ keys: [String]) -> Bool {
        let copies = keys.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        let paths: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
        return sakadu_workspaces_set_places(raw, paths, paths.count)
    }

    func setNewTabPlace(_ path: String) -> Bool { sakadu_workspaces_set_new_tab(raw, path) }

    /// 사이드바 패널을 열어 두었는가 (세션의 side: Windows와 같은 값. 세션 파일이 없으면 연다)
    var panelOpen: Bool { sakadu_workspaces_panel_open(raw) }
    /// 사이드바 패널을 열고 접는다 (저장할 때 세션 파일에 side=main·none으로)
    @discardableResult
    func setPanelOpen(_ open: Bool) -> Bool { sakadu_workspaces_set_panel_open(raw, open) }

    /// 사이드바 너비 (세션의 sidew: Windows와 같은 값, 같은 범위). 고친 적이 없으면 nil (화면의 기본 너비를 쓴다)
    var sideWidth: CGFloat? {
        let v = sakadu_workspaces_side_width(raw)
        return v > 0 ? CGFloat(v) : nil
    }
    /// 사이드바 너비를 적는다 (저장할 때 세션 파일에). 바뀌었으면 true.
    /// 형식에서 220은 Windows의 기본 너비라 '고친 적 없음'으로 읽힌다: 꼭 220으로 끌면 221로 적는다 (날짜 열의 140과 같다)
    @discardableResult
    func setSideWidth(_ width: CGFloat) -> Bool {
        let v = width.rounded()
        return sakadu_workspaces_set_side_width(raw, Float(v == 220 ? 221 : v))
    }

    func side(_ which: Side) -> Bool { sakadu_workspaces_side(raw, which.rawValue) }
    /// 바뀌었으면 true
    @discardableResult
    func setSide(_ which: Side, _ on: Bool) -> Bool { sakadu_workspaces_set_side(raw, which.rawValue, on) }

    /// 다녀간 폴더를 최근 위치 맨 앞에 둔다 (같은 폴더는 한 번만, 20개까지. 저장할 때 세션 파일에 적힌다)
    @discardableResult
    func noteRecent(_ path: String) -> Bool { sakadu_workspaces_note_recent(raw, path) }
    func forgetRecent(_ path: String) { sakadu_workspaces_forget_recent(raw, path) }
    /// 최근 위치를 모두 지운다 (설정 › 최근 위치 비우기). 지운 수
    @discardableResult
    func clearRecent() -> Int { Int(sakadu_workspaces_clear_recent(raw)) }
    /// 새 탭(⌘T·+)을 열 곳 (세션의 newtab2, Windows와 같은 값): "::start" 시작 화면, "::same" 같은 폴더, 또는 폴더
    var newTabPlace: String {
        guard let s = sakadu_workspaces_new_tab(raw) else { return PaneTab.startPath }
        defer { sakadu_string_free(s) }
        return String(cString: s)
    }

    /// 최근 위치들 (최근 것이 앞)
    var recent: [String] {
        guard let r = sakadu_workspaces_recent(raw) else { return [] }
        defer { sakadu_rows_free(r) }
        return Core.rows(r).map(\.path)
    }

    /// 지금 공간에 그 경로가 고정돼 있는지
    func isPinned(_ path: String) -> Bool { sakadu_workspaces_pinned(raw, path) }
    /// 지금 공간의 고정한 줄에 이름을 붙인다 (빈 이름이면 경로의 끝 이름) / gap번째 틈에 끌어 놓는다 (틈은 끄는 줄도 센 번호). 바뀌었으면 true
    func namePin(_ path: String, _ name: String) -> Bool { sakadu_workspaces_name_pin(raw, path, name) }
    func dropPin(_ path: String, gap: Int) -> Bool { sakadu_workspaces_drop_pin(raw, path, max(0, gap)) }

    /// i번 공간의 이름을 고친다 (비었거나 그대로면 두고, 겹치면 번호가 붙는다). 고쳤으면 true
    func rename(_ i: Int, to name: String) -> Bool { i >= 0 && sakadu_workspaces_rename(raw, i, name) }

    /// i번 공간을 지운다 (마지막 하나는 지우지 않는다). 지웠으면 true
    @discardableResult
    func remove(_ i: Int) -> Bool { i >= 0 && sakadu_workspaces_remove(raw, i) }

    /// 파일에 저장한다. 못 했으면 그 까닭
    func save() -> String? {
        var err: UnsafeMutablePointer<CChar>?
        if sakadu_workspaces_save(raw, &err) { return nil }
        defer { sakadu_string_free(err) }
        return err.map { String(cString: $0) } ?? "저장하지 못했어요"
    }
}

/// 디자인 값 (공용 코드 palette·ui·typo·icons, docs/design-rules.md). Windows와 같은 값이다
nonisolated enum Design {
    /// 밝게·어둡게 테마의 색. accent는 강조 색 키("blue" …, "system"), system은 맥의 강조 색 ("system"일 때)
    static func theme(dark: Bool, accent: String, system: SakaduRgba) -> SakaduTheme {
        var t = SakaduTheme()
        sakadu_theme(dark, accent, system, &t)
        return t
    }

    /// 이름 있는 강조 색 (작업 공간 색). "system"과 모르는 키는 nil
    static func accentColor(_ key: String, dark: Bool) -> SakaduRgba? {
        var c = SakaduRgba()
        return sakadu_accent_color(key, dark, &c) ? c : nil
    }

    /// 색 면(작업 공간 타일) 위의 그림 색: 흰색과 검정 가운데 더 또렷한 쪽
    static func inkOn(_ bg: SakaduRgba) -> SakaduRgba { sakadu_ink_on(bg) }

    static let metrics = sakadu_metrics()

    /// 글자 단계 (sakadu_type_style의 번호)
    enum Step: UInt32 { case title = 0, normal, strong, meta, small, caption, label }
    static func type(_ t: Step) -> SakaduTypeStyle {
        var s = SakaduTypeStyle()
        _ = sakadu_type_style(t.rawValue, &s)
        return s
    }
}

/// 자리 계산: Windows와 같은 공용 계산(sakadu::ui)을 부른다. 좌표는 위가 0이다 (뒤집은 뷰에서 그대로 쓴다)
nonisolated enum Geom {
    static func rect(_ r: SakaduRect) -> CGRect {
        CGRect(x: CGFloat(r.l), y: CGFloat(r.t), width: CGFloat(r.r - r.l), height: CGFloat(r.b - r.t))
    }

    static func sakadu(_ r: CGRect) -> SakaduRect {
        SakaduRect(l: Float(r.minX), t: Float(r.minY), r: Float(r.maxX), b: Float(r.maxY))
    }

    /// 칸 자리를 칸 번호 차례로 (화면 나누기 layout은 저장 번호. split.x 세로 줄, split.y 가로 줄의 비율)
    static func paneRects(area: CGRect, split: CGPoint, layout: UInt8) -> [CGRect] {
        var out = [SakaduRect](repeating: SakaduRect(), count: 4)
        let n = sakadu_pane_rects(sakadu(area), Float(split.x), Float(split.y), layout, &out, out.count)
        return out.prefix(n).map(rect)
    }

    /// 칸 사이 틈: 세로 틈, 가로 틈, 두 줄이 만나는 곳 (없으면 nil)
    static func splitters(area: CGRect, split: CGPoint, layout: UInt8) -> (vertical: CGRect?, horizontal: CGRect?, cross: CGRect?) {
        var v = SakaduRect(), h = SakaduRect(), c = SakaduRect()
        let bits = sakadu_splitters(sakadu(area), Float(split.x), Float(split.y), layout, &v, &h, &c)
        return (bits & 1 != 0 ? rect(v) : nil, bits & 2 != 0 ? rect(h) : nil, bits & 4 != 0 ? rect(c) : nil)
    }

    /// 나눔 비율의 범위 (끌 때도 저장할 때도)
    static let splitRange: ClosedRange<CGFloat> = {
        var lo: Float = 0, hi: Float = 0
        sakadu_split_range(&lo, &hi)
        return CGFloat(lo)...CGFloat(hi)
    }()

    /// 칸 안 자리 (Windows 짜임). 폭 0은 없는 것
    struct Pane {
        var head, back, fwd, up, refresh, crumb, copy, view, header, list, foot, status, address, filter: CGRect
    }

    static func pane(_ r: CGRect) -> Pane {
        let g = sakadu_pane_geom(sakadu(r))
        return Pane(head: rect(g.head), back: rect(g.back), fwd: rect(g.fwd), up: rect(g.up), refresh: rect(g.refresh), crumb: rect(g.crumb),
                    copy: rect(g.copy), view: rect(g.view), header: rect(g.header), list: rect(g.list), foot: rect(g.foot), status: rect(g.status),
                    address: rect(g.address), filter: rect(g.filter))
    }

    /// 탭 칩과 새 탭이 놓일 곳 (칸 pane의 탭 줄에서 오른쪽 right 폭을 뺀 곳)
    static func chipStrip(pane: CGRect, right: CGFloat) -> CGRect { rect(sakadu_chip_strip(sakadu(pane), Float(right))) }

    /// 칩 줄의 돋보기 자리 (오른쪽 자리 right 바로 왼쪽). 칸이 좁으면 폭 0
    static func findButton(pane: CGRect, right: CGRect) -> CGRect { rect(sakadu_find_button(sakadu(pane), sakadu(right))) }

    /// 이름 글자 폭 textW에 맞춘 탭 칩 폭 (칸의 탭 수 tabs)
    static func tabNaturalW(_ textW: CGFloat, tabs: Int) -> CGFloat { CGFloat(sakadu_tab_natural_w(Float(textW), tabs)) }

    /// 탭 칩 자리 (가려진 칩은 폭 0)와 새 탭(+) 자리
    static func tabRects(strip: CGRect, natural: [CGFloat], active: Int) -> (chips: [CGRect], add: CGRect) {
        let n = natural.map { Float($0) }
        var out = [SakaduRect](repeating: SakaduRect(), count: n.count)
        let add = sakadu_tab_rects(sakadu(strip), n, n.count, max(0, active), &out)
        return (out.map(rect), rect(add))
    }

    /// 가려진 탭이 있는 쪽 끝의 표시 자리 [앞쪽, 뒤쪽] (ui::tab_more). 없으면 폭 0
    static func tabMore(_ chips: [CGRect]) -> [CGRect] {
        let c = chips.map(sakadu)
        return [true, false].map { rect(sakadu_tab_more(c, c.count, $0)) }
    }

    /// 탭 칩 안의 닫기 단추
    static func tabClose(_ chip: CGRect) -> CGRect { rect(sakadu_tab_close_rect(sakadu(chip))) }

    /// 경로 조각 자리 (ui::crumb_layout): widths는 조각마다 글자 폭 + CRUMB_PAD 양쪽.
    /// first: 보이는 첫 조각, ellipsis: 맨 앞이 "…" 자리인지, spans: 놓을 (x0, x1)들 ("…"이 있으면 그것부터)
    static func crumbLayout(widths: [CGFloat], area: CGRect) -> (first: Int, ellipsis: Bool, spans: [(x0: CGFloat, x1: CGFloat)]) {
        let w = widths.map { Float($0) }
        var out = [Float](repeating: 0, count: (w.count + 1) * 2)
        var first = 0
        var ellipsis = false
        let n = sakadu_crumb_layout(w, w.count, sakadu(area), &out, w.count + 1, &first, &ellipsis)
        return (first, ellipsis, (0..<n).map { (CGFloat(out[$0 * 2]), CGFloat(out[$0 * 2 + 1])) })
    }

    /// 작업 막대 단추 자리 (막대 안의 좌표, 높이 workbar_h). 폭 0은 없는 단추
    struct Toolbar {
        var layout, tools, newFolder, hidden, search: CGRect
    }

    static func toolbar(left: CGFloat, right: CGFloat, newFolder: Bool, hidden: Bool, search: Bool, searchW: CGFloat) -> Toolbar {
        var spec = SakaduToolbarSpec()
        spec.left = Float(left)
        spec.right = Float(right)
        spec.new_folder = newFolder
        spec.hidden = hidden
        spec.search = search
        spec.search_w = Float(searchW)
        let g = sakadu_toolbar_geom(spec)
        return Toolbar(layout: rect(g.layout), tools: rect(g.tools), newFolder: rect(g.new_folder), hidden: rect(g.hidden), search: rect(g.search))
    }

    /// 작업 막대의 새 버전 칩 (막대 안의 좌표). close 폭 0은 닫기 단추가 없는 것, isShort면 짧은 글자로
    struct UpdateSpot {
        var chip, text, close: CGRect
        var isShort: Bool
    }

    /// 칸 나누기 단추(layout) 바로 왼쪽. full·short: 두 글자의 폭. 둘 자리가 없으면 nil
    static func updateChip(left: CGFloat, layout: CGRect, full: CGFloat, short: CGFloat, closable: Bool) -> UpdateSpot? {
        var c = SakaduUpdateChip()
        guard sakadu_update_chip(Float(left), sakadu(layout), Float(full), Float(short), closable, &c) else { return nil }
        return UpdateSpot(chip: rect(c.chip), text: rect(c.text), close: rect(c.close), isShort: c.short_text)
    }
}

// ── 새 버전 ──

/// 릴리스 번호 (0.29.0)와 그 버전의 맥용 파일 (규칙은 Rust: sakadu::update)
nonisolated struct UpdateVersion: Sendable, Equatable {
    fileprivate let raw: SakaduVersion

    static func == (a: UpdateVersion, b: UpdateVersion) -> Bool {
        (a.raw.major, a.raw.minor, a.raw.patch) == (b.raw.major, b.raw.minor, b.raw.patch)
    }

    /// 최신 릴리스 주소가 넘겨준 주소에서 읽는다. 지금보다 새것이 아니면 nil
    init?(newerIn url: String) {
        var v = SakaduVersion()
        guard sakadu_update_newer(url, &v) else { return nil }
        raw = v
    }

    var text: String { UpdateRule.take(sakadu_update_version_text(raw)) ?? "" }
    var zipURL: String { UpdateRule.take(sakadu_update_zip_url(raw)) ?? "" }
    var sumURL: String { UpdateRule.take(sakadu_update_sum_url(raw)) ?? "" }
    /// 검사값 파일의 내용에서 이 버전 압축 파일의 검사값 (소문자 16진수)
    func sum(in text: String) -> String? { UpdateRule.take(sakadu_update_sum(text, raw)) }
    /// 지금 알려도 되는지 (꺼 두었거나 '나중에'를 누른 지 얼마 안 됐으면 아니다)
    var mayTell: Bool { sakadu_update_may_tell(raw) }
    /// 하루 동안 알리지 않는다
    func putOff() { _ = sakadu_update_put_off(raw) }
}

/// 새 버전 알림의 단계 (글자는 Rust: sakadu::update::Stage. Windows와 같다)
nonisolated enum UpdateStage: Sendable, Equatable {
    case ready(UpdateVersion), getting(UInt8), installing, failed

    private var raw: SakaduUpdateStage {
        var s = SakaduUpdateStage()
        switch self {
        case .ready(let v): (s.kind, s.version) = (1, v.raw)
        case .getting(let p): (s.kind, s.percent) = (2, p)
        case .installing: s.kind = 3
        case .failed: s.kind = 4
        }
        return s
    }

    var text: String { UpdateRule.take(sakadu_update_text(raw, false)) ?? "" }
    var short: String { UpdateRule.take(sakadu_update_text(raw, true)) ?? "" }
    /// 누르면 무슨 일이 있는지. 누를 수 없는 동안은 nil
    var tip: String? { UpdateRule.take(sakadu_update_tip(raw)) }
    /// 누르거나 닫을 수 있는지 (받고 바꾸는 동안은 아니다)
    var isIdle: Bool {
        switch self {
        case .ready, .failed: true
        case .getting, .installing: false
        }
    }
    func log() { sakadu_update_log(raw) }
}

/// 업데이트하지 못한 까닭 (sakadu_update_note의 번호)
nonisolated enum UpdateTrouble: UInt8, Error {
    case network, broken, noWrite, busy, moved, oldSystem
    var text: String { UpdateRule.note(rawValue) }
}

/// 설정의 '지금 확인'을 누른 뒤 (Rust: sakadu::update::ByHand). 새 버전을 찾으면 그 버전의 '업데이트' 단추가 대신 보인다
nonisolated enum UpdateByHand: UInt8, Sendable {
    case idle, asking, latest, unknown

    /// 설정의 새 버전 줄에 보일 말
    var text: String { UpdateRule.take(sakadu_update_by_hand_text(rawValue)) ?? "" }
    func log() { sakadu_update_by_hand_log(rawValue) }
}

/// 새 버전 확인의 규칙과 설정 (Rust: sakadu::update)
nonisolated enum UpdateRule {
    static let times = sakadu_update_rules()
    static var latestURL: String { take(sakadu_update_latest_url()) ?? "" }
    static var userAgent: String { take(sakadu_update_user_agent()) ?? "" }
    static var laterTip: String { note(6) }
    static var restartYourself: String { note(7) }
    /// 넘겨준 주소에서 버전을 읽을 수 있는지
    static func isRelease(_ url: String) -> Bool { sakadu_update_is_release(url) }
    /// 확인하고 알릴지 (설정 폴더의 update.txt)
    static var check: Bool { sakadu_update_check() }
    /// 적지 못하면 false
    static func setCheck(_ on: Bool) -> Bool { sakadu_update_set_check(on) }
    static func percent(_ got: Int64, of total: Int64) -> UInt8 { sakadu_update_percent(UInt64(max(0, got)), UInt64(max(0, total))) }

    fileprivate static func note(_ which: UInt8) -> String { take(sakadu_update_note(which)) ?? "" }
    fileprivate static func take(_ s: UnsafeMutablePointer<CChar>?) -> String? {
        defer { sakadu_string_free(s) }
        return s.map { String(cString: $0) }
    }
}

enum Core {
    static var version: String { String(cString: sakadu_core_version()) }

    /// 즐겨찾기 (어느 공간에서나 보이는 것). 파일이 아직 없으면 nil (사이드바가 맥의 기본 폴더들을 보인다)
    static func favorites() -> [SideItem]? {
        guard sakadu_favorites_exist(), let r = sakadu_favorites_load() else { return nil }
        defer { sakadu_rows_free(r) }
        return rows(r)
    }

    /// 즐겨찾기에 넣고 저장한다 (이미 있는 것은 그대로). 새로 넣은 개수, 저장하지 못했으면 그 까닭
    static func addFavorites(_ items: [(path: String, isDir: Bool)]) -> Result<Int, CoreError> {
        let c = items.map { strdup($0.path) }
        defer { c.forEach { free($0) } }
        var ptrs = c.map { UnsafePointer<CChar>($0) }
        var dirs = items.map(\.isDir)
        var err: UnsafeMutablePointer<CChar>?
        let n = sakadu_favorites_add(&ptrs, &dirs, items.count, &err)
        defer { sakadu_string_free(err) }
        return n >= 0 ? .success(n) : .failure(CoreError(message: err.map { String(cString: $0) } ?? "저장하지 못했어요"))
    }

    /// 즐겨찾기를 고치고 저장하는 연결부 함수를 부른다. 바뀌었으면 true, 저장하지 못했으면 그 까닭
    private static func favoriteChange(_ call: (UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> Bool) -> Result<Bool, CoreError> {
        var err: UnsafeMutablePointer<CChar>?
        let done = call(&err)
        defer { sakadu_string_free(err) }
        return err.map { .failure(CoreError(message: String(cString: $0))) } ?? .success(done)
    }

    /// 그 경로의 즐겨찾기에 표시 이름을 붙인다 (빈 이름이면 원래 이름으로)
    static func nameFavorite(_ path: String, _ name: String) -> Result<Bool, CoreError> { favoriteChange { sakadu_favorites_name(path, name, $0) } }
    /// 그 경로의 즐겨찾기를 그룹 group(nil이면 그룹 없음)의 index번째 자리로 옮긴다 (index는 그 항목을 빼낸 뒤의 자리)
    static func moveFavorite(_ path: String, group: Int?, index: Int) -> Result<Bool, CoreError> {
        favoriteChange { sakadu_favorites_move(path, group ?? -1, max(0, index), $0) }
    }
    /// 그 경로의 즐겨찾기를 보이는 줄들 사이 gap번째 틈에 끌어 놓는다 (틈은 끄는 줄도 센 번호)
    static func dropFavorite(_ path: String, gap: Int) -> Result<Bool, CoreError> { favoriteChange { sakadu_favorites_drop(path, max(0, gap), $0) } }
    static func dropFavoriteGroup(_ g: Int, gap: Int) -> Result<Bool, CoreError> { favoriteChange { sakadu_favorites_group_drop(g, max(0, gap), $0) } }
    /// 새 그룹을 맨 끝에 만든다 ('새 그룹'). 그 그룹의 번호
    static func addFavoriteGroup() -> Result<Int, CoreError> {
        var at = -1
        return favoriteChange { at = sakadu_favorites_group_add($0); return at >= 0 }.map { _ in at }
    }
    static func nameFavoriteGroup(_ g: Int, _ name: String) -> Result<Bool, CoreError> { favoriteChange { sakadu_favorites_group_name(g, name, $0) } }
    static func collapseFavoriteGroup(_ g: Int, _ collapsed: Bool) -> Result<Bool, CoreError> { favoriteChange { sakadu_favorites_group_collapse(g, collapsed, $0) } }
    /// 그룹 from을 자리 to로 (to는 옮긴 뒤의 자리)
    static func moveFavoriteGroup(_ from: Int, to: Int) -> Result<Bool, CoreError> { favoriteChange { sakadu_favorites_group_move(from, max(0, to), $0) } }
    /// 그룹을 없앤다: keepItems면 안의 것은 그룹 없는 자리로 옮기고(그룹 풀기), 아니면 함께 지운다
    static func removeFavoriteGroup(_ g: Int, keepItems: Bool) -> Result<Bool, CoreError> { favoriteChange { sakadu_favorites_group_remove(g, keepItems, $0) } }

    /// 즐겨찾기에서 빼고 저장한다. 뺐으면 true
    static func removeFavorite(_ path: String) -> Result<Bool, CoreError> {
        var err: UnsafeMutablePointer<CChar>?
        let done = sakadu_favorites_remove(path, &err)
        defer { sakadu_string_free(err) }
        return err == nil ? .success(done) : .failure(CoreError(message: String(cString: err!)))
    }

    static func rows(_ r: OpaquePointer) -> [SideItem] {
        let n = sakadu_rows_count(r)
        guard n > 0, let items = sakadu_rows_items(r) else { return [] }
        return (0..<n).map { i in
            let row = items[i]
            return SideItem(
                name: String(cString: row.name), path: String(cString: row.path), isDir: row.is_dir,
                isGroup: row.kind == 1, collapsed: row.collapsed)
        }
    }
}

// ── 명령 메뉴 ──

/// 명령 메뉴의 맞추기 규칙 (Rust: sakadu::ui::commands. Windows판과 같다)
nonisolated enum CommandMatch {
    /// 이름이 친 글자에 맞는 정도: 0 앞부분, 1 가운데, 2 초성. 맞지 않으면 nil (친 글자가 비면 0)
    static func score(_ name: String, typed: String) -> Int? {
        let s = sakadu_cmd_score(name, typed)
        return s < 0 ? nil : Int(s)
    }

    /// 이름에서 친 글자에 맞은 곳 (굵게 보일 곳). 이름은 합친 꼴로 넘긴다. 맞은 곳이 없으면 nil
    static func span(_ name: String, typed: String) -> NSRange? {
        var (at, len) = (UInt32(0), UInt32(0))
        return sakadu_cmd_match(name, typed, &at, &len) ? NSRange(location: Int(at), length: Int(len)) : nil
    }

    /// 친 글자가 경로처럼 보이는가 (/…, ~, ~/…, smb:// 같은 공유 주소)
    static func looksLikePath(_ typed: String) -> Bool { sakadu_cmd_looks_like_path(typed) }
}

// ── 미리 보기 카드 ──

/// 미리 보기 카드의 규칙 (Rust: sakadu::ui::preview_card. Windows판과 같다)
nonisolated enum CardRule {
    enum Kind { case image, text, page, video, audio }

    /// 맥이 따로 넣는 것 없이 재생하는 동영상·소리 (mkv·webm·avi·wmv·ogg 같은 것은 맥이 재생하지 못해 카드로 보이지 않는다)
    static let videoExts: Set<String> = ["mp4", "mov", "m4v"]
    static let audioExts: Set<String> = ["mp3", "m4a", "aac", "wav", "aiff", "aif", "flac", "caf"]

    /// 카드로 볼 수 있는 파일인지: 그림·글은 공용 목록, PDF는 맥이 첫 쪽을 그려 줘서 더한다 (시안의 '쪽').
    /// 동영상·소리도 맥 쪽에서 더한다 (맥이 재생하는 형식만)
    static func kind(ext: String) -> Kind? {
        let e = ext.lowercased()
        if e == "pdf" { return .page }
        if videoExts.contains(e) { return .video }
        if audioExts.contains(e) { return .audio }
        switch sakadu_card_kind(ext) {
        case 1: return .image
        case 2: return .text
        default: return nil
        }
    }

    /// 카드를 놓을 칸과 자리 (위가 0인 좌표). panes는 보이는 칸의 본문 자리, active는 지금 칸. 놓을 곳이 없으면 nil
    /// large면 크게 보기: 놓인 칸을 채운다 (지금 칸이면 왼쪽의 이름 자리는 남긴다)
    static func place(panes: [CGRect], active: Int, large: Bool = false) -> (host: Int, frame: CGRect)? {
        var v: [Float] = []
        for r in panes { v += [Float(r.minX), Float(r.minY), Float(r.maxX), Float(r.maxY)] }
        var out = [Float](repeating: 0, count: 4)
        let host = sakadu_card_place(v, panes.count, active, large, &out)
        guard host >= 0 else { return nil }
        return (host, CGRect(x: CGFloat(out[0]), y: CGFloat(out[1]), width: CGFloat(out[2] - out[0]), height: CGFloat(out[3] - out[1])))
    }
}

// ── 탭 끌기 ──

/// 한 줄로 늘어선 탭을 끌 때 보일 자리 (Windows와 같은 계산)
struct StripPlan: Equatable {
    /// 각 탭의 시작 (이 줄에서 끌어낸 탭은 nil)
    var targets: [CGFloat?]
    /// 놓을 자리 (원래 차례의 번호: 그 앞에 넣는다. 끝이면 탭 수)
    var insert: Int
    /// 마지막 탭 다음 자리 (새 탭 단추가 놓일 곳)
    var end: CGFloat

    /// skip: 이 줄에서 끌어낸 탭. drop: 이 줄에 놓으려는 카드의 가운데와 너비
    static func make(sizes: [CGFloat], origin: CGFloat, gap: CGFloat = 0, skip: Int? = nil, drop: (center: CGFloat, width: CGFloat)? = nil) -> StripPlan {
        let v = sizes.map { Float($0) }
        var out = [Float](repeating: 0, count: v.count)
        var end: Float = 0
        let insert = sakadu_strip_plan(v, v.count, Float(origin), Float(gap), skip ?? -1, drop != nil, Float(drop?.center ?? 0), Float(drop?.width ?? 0), &out, &end)
        return StripPlan(targets: out.map { $0.isNaN ? nil : CGFloat($0) }, insert: insert, end: CGFloat(end))
    }
}

/// 확장자별 우클릭 메뉴 줄 (#179, Windows와 같은 파일 menus.txt): 파일 종류마다 '열기' 바로 아래에 둘 앱.
/// 맥에서 찾을 이름은 앱의 번들 id다 (없으면 앱의 경로). 열 때 그 파일을 열 수 있는 앱 목록에서 다시 찾는다
enum MenuApps {
    struct App: Equatable {
        /// 확장자: 작은 글자, 점 없이
        var ext: String
        /// 메뉴에 보일 앱 이름
        var name: String
        /// 다시 찾을 이름 (번들 id나 앱 경로)
        var id: String
        /// 메뉴 줄의 글 ("Photoshop에서 열기". Windows와 같다)
        var label: String { "\(name)에서 열기" }
    }

    private static func parse(_ raw: UnsafeMutablePointer<CChar>?) -> [App] {
        guard let raw else { return [] }
        defer { sakadu_string_free(raw) }
        return String(cString: raw).split(separator: "\n").compactMap { line in
            let f = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            return f.count >= 3 ? App(ext: f[0], name: f[1], id: f[2]) : nil
        }
    }

    /// 둔 줄 모두, 메뉴의 차례대로
    static func all() -> [App] { parse(sakadu_menus_list()) }

    /// 고른 파일들 모두에 둔 앱들 (파일마다 그 확장자에 같은 앱을 두었을 때만)
    static func forFiles(_ paths: [String]) -> [App] {
        guard !paths.isEmpty else { return [] }
        let copies = paths.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        let ptrs: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
        return parse(sakadu_menus_for_files(ptrs, ptrs.count))
    }

    /// 경로의 확장자 (작은 글자, 점 없이). 없으면 nil
    static func ext(of path: String) -> String? {
        guard let raw = sakadu_menus_ext_of(path) else { return nil }
        defer { sakadu_string_free(raw) }
        return String(cString: raw)
    }

    enum Toggled: Equatable {
        case on, off
        /// 바꾸지 못했다: 알릴 말
        case refused(String)
    }

    /// 그 확장자에 그 앱을 두거나, 이미 두었으면 뺀다 (바로 저장한다)
    static func toggle(ext: String, name: String, id: String) -> Toggled {
        var err: UnsafeMutablePointer<CChar>?
        let r = sakadu_menus_toggle(ext, name, id, &err)
        let why = err.map { String(cString: $0) }
        sakadu_string_free(err)
        switch r {
        case 1: return .on
        case 0: return .off
        case -1: return .refused(why ?? "더 둘 수 없어요")
        case -3: return .refused("우클릭 메뉴를 저장하지 못했어요: \(why ?? "")")
        default: return .refused("그 앱은 메뉴에 둘 수 없어요")
        }
    }

    /// k번째 줄을 한 칸 위나 아래로 (바로 저장한다). 저장하지 못했으면 알릴 말
    static func move(_ k: Int, up: Bool) -> String? {
        var err: UnsafeMutablePointer<CChar>?
        _ = sakadu_menus_move(k, up, &err)
        defer { sakadu_string_free(err) }
        return err.map { "우클릭 메뉴를 저장하지 못했어요: \(String(cString: $0))" }
    }

    /// k번째 줄을 뺀다 (바로 저장한다). 저장하지 못했으면 알릴 말
    static func remove(_ k: Int) -> String? {
        var err: UnsafeMutablePointer<CChar>?
        _ = sakadu_menus_remove(k, &err)
        defer { sakadu_string_free(err) }
        return err.map { "우클릭 메뉴를 저장하지 못했어요: \(String(cString: $0))" }
    }
}

/// 탭 여러 개 고르기 (#159): 고르는 규칙, 닫은 뒤의 지금 탭, 덩어리로 옮긴 차례 (Windows와 같은 공용 코드 `ui::tab_pick`).
/// 번호는 그 칸의 탭 차례, 고른 것은 작은 것부터
enum TabPick {
    /// ⌘(add: 넣고 빼기)·⇧(range: 지금 탭부터 누른 탭까지)+클릭으로 새로 고른 탭. 지금 탭은 늘 든다
    static func click(n: Int, active: Int, picked: [Int], tab: Int, add: Bool, range: Bool) -> [Int] {
        guard n > 0, active < n else { return [] }
        var out = [Int](repeating: 0, count: n)
        let k = sakadu_tab_pick_click(n, active, picked, picked.count, tab, add, range, &out)
        return Array(out.prefix(k))
    }

    /// closing을 닫은 뒤의 지금 탭 (남은 탭 차례의 번호). 남는 탭이 없으면 nil
    static func activeAfterClose(n: Int, active: Int, closing: [Int]) -> Int? {
        let k = sakadu_tab_active_after_close(n, active, closing, closing.count)
        return k < 0 ? nil : k
    }

    /// picked를 원래 차례의 at 앞으로 한 덩어리로 옮긴 차례 (옛 번호들)
    static func movedOrder(n: Int, picked: [Int], at: Int) -> [Int] {
        guard n > 0 else { return [] }
        var out = [Int](repeating: 0, count: n)
        let k = sakadu_tab_moved_order(n, picked, picked.count, at, &out)
        return Array(out.prefix(k))
    }
}

// ── 이름 검색 ──

/// 찾은 결과 하나
nonisolated struct SearchHit: Sendable, Equatable {
    /// 전체 경로 (한글은 합친 꼴. 맥 디스크는 이 경로로도 연다)
    let path: String
    let name: String
    let isDir: Bool

    var parent: String { (path as NSString).deletingLastPathComponent }
    var isPackage: Bool { isDir && Kinds.isPackageExt((name as NSString).pathExtension.lowercased()) }
    /// 안으로 들어가는 폴더 (패키지는 파일처럼)
    var isFolder: Bool { isDir && !isPackage }
}

/// 한 번 찾은 결과
nonisolated struct SearchResult: Sendable {
    let query: String
    let hits: [SearchHit]
    /// 맞는 것 전체 수 (hits보다 많을 수 있다)
    let total: Int
    let micros: UInt64
}

/// 결과 거르기 (규칙과 이름은 Rust: sakadu::search): 종류 번호와, 수정한 지 며칠 안인지 (0이면 언제든)
nonisolated struct SearchFilter: Sendable, Equatable {
    var kind: UInt32 = 0
    var days: UInt32 = 0
    var isNone: Bool { kind == 0 && days == 0 }

    /// 걸러 보는 것을 한 줄로 ("그림 · 7일 안"). 거르지 않으면 빈 글자
    var label: String {
        guard let c = sakadu_search_filter_label(kind, days) else { return "" }
        defer { sakadu_string_free(c) }
        return String(cString: c)
    }

    /// 고를 수 있는 종류(번호는 순서대로)와 날짜(날 수, 이름)
    static let choices: (kinds: [String], days: [(days: UInt32, name: String)]) = {
        guard let r = sakadu_search_filters() else { return ([], []) }
        defer { sakadu_rows_free(r) }
        let n = sakadu_rows_count(r)
        guard n > 0, let items = sakadu_rows_items(r) else { return ([], []) }
        var kinds: [String] = [], days: [(UInt32, String)] = []
        for i in 0..<n {
            let name = String(cString: items[i].name)
            if items[i].kind == 0 { kinds.append(name) } else { days.append((UInt32(String(cString: items[i].path)) ?? 0, name)) }
        }
        return (kinds, days)
    }()
}

nonisolated struct SearchStatus: Sendable {
    var ready = false
    var entries = 0
    var denied = 0
}

/// 이름 검색 색인 (Rust: sakadu::search). 폴더 이름을 메모리에만 두고, 맥의 변경 기록으로 최신으로 둔다.
/// 앱에 하나만 둔다. 찾기는 어느 줄에서나 (입력할 때마다 뒷줄에서 찾는다)
nonisolated final class SearchIndex: @unchecked Sendable {
    /// 색인이 바뀌었다는 알림을 받을 곳. C 쪽에는 손잡이(포인터)만 넘긴다
    private final class Notice {
        let call: @Sendable () -> Void
        init(_ call: @escaping @Sendable () -> Void) { self.call = call }
    }

    private let raw: OpaquePointer
    private let notice: Notice
    /// 훑는 맨 위 폴더들
    let roots: [String]

    /// 훑기를 시작한다 (바로 돌아온다). roots가 비면 앱의 범위(홈·응용 프로그램, 설정에서 더한 폴더).
    /// onChange는 다른 줄에서 불린다 (훑는 동안은 0.25초마다, 그 뒤로는 디스크가 바뀔 때)
    /// asking은 roots를 줄 때(시험) 그 가운데 맥이 접근을 묻는 폴더로 칠 것
    init(roots: [String] = [], asking: [String] = [], onChange: @escaping @Sendable () -> Void) {
        let notice = Notice(onChange)
        self.notice = notice
        let ctx = Unmanaged.passUnretained(notice).toOpaque()
        let changed: SakaduSearchChanged = { ctx in
            guard let ctx else { return }
            Unmanaged<Notice>.fromOpaque(ctx).takeUnretainedValue().call()
        }
        let copies = roots.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        let asks = asking.map { strdup($0) }
        defer { asks.forEach { free($0) } }
        var ptrs: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
        var askPtrs: [UnsafePointer<CChar>?] = asks.map { UnsafePointer($0) }
        let handle: OpaquePointer = ptrs.withUnsafeMutableBufferPointer { r in
            askPtrs.withUnsafeMutableBufferPointer { a in sakadu_search_start(r.baseAddress, r.count, a.baseAddress, a.count, changed, ctx) }
        }
        raw = handle
        self.roots = (0..<sakadu_search_root_count(handle)).compactMap { sakadu_search_root(handle, $0).map { String(cString: $0) } }
    }

    // 알림을 끊고 멈춘 뒤에 notice를 놓는다 (deinit 본문이 먼저 돈다)
    deinit { sakadu_search_free(raw) }

    /// 전에 검색을 쓴 적이 있다: 앱이 시작할 때 미리 훑어 둔다
    static var wanted: Bool { sakadu_search_wanted() }

    /// 검색을 쓰기 시작했다고 적는다 (다음 실행부터 시작할 때 훑는다)
    static func remember() { sakadu_search_remember() }

    /// 설정 창: 앱을 켤 때 미리 훑을지를 적는다 (search.txt). 적지 못하면 false
    static func setWanted(_ on: Bool) -> Bool { sakadu_search_set_wanted(on) }

    /// 설정 창의 찾을 곳 (search.txt): iCloud Drive도 찾는가
    static var icloud: Bool { sakadu_search_icloud() }
    static func setICloud(_ on: Bool) -> Bool { sakadu_search_set_icloud(on) }
    /// 더 찾을 폴더들 (외장 디스크·NAS의 폴더 따위)
    static var folders: [String] {
        guard let r = sakadu_search_folders() else { return [] }
        defer { sakadu_rows_free(r) }
        return paths(r)
    }
    /// 넣고 뺀다. 바뀐 것이 없거나 적지 못하면 false
    static func addFolder(_ path: String) -> Bool { sakadu_search_folder_add(path) }
    static func removeFolder(_ path: String) -> Bool { sakadu_search_folder_remove(path) }

    /// 줄 묶음의 경로들 (어느 줄에서나)
    private static func paths(_ r: OpaquePointer) -> [String] {
        let n = sakadu_rows_count(r)
        guard n > 0, let items = sakadu_rows_items(r) else { return [] }
        return (0..<n).map { String(cString: items[$0].path) }
    }

    /// 읽지 못한 폴더 가운데 맥이 접근을 묻는 것들 (맥의 설정에서 허용할 수 있다)
    var denied: [String] {
        guard let r = sakadu_search_denied(raw) else { return [] }
        defer { sakadu_rows_free(r) }
        return Self.paths(r)
    }

    /// dir이 훑는 범위 안인가 (밖이면 그 폴더로 좁혀 찾아도 나오지 않는다)
    func covers(_ dir: String) -> Bool { sakadu_search_covers(raw, dir) }

    var status: SearchStatus {
        let s = sakadu_search_status(raw)
        return SearchStatus(ready: s.ready, entries: Int(s.entries), denied: Int(s.denied))
    }

    /// 할 일이 없어질 때까지 기다린다 (시험·창 그림)
    @discardableResult
    func settle(ms: UInt64) -> Bool { sakadu_search_settle(raw, ms) }

    /// 이름으로 찾는다 (검색어 규칙은 Windows판과 같다). 위에서부터 limit개
    /// filter로 종류와 수정한 날짜를 거른다 (날짜는 디스크에서 읽는다)
    func find(_ text: String, scope: String? = nil, limit: Int = 200, filter: SearchFilter = SearchFilter()) -> SearchResult {
        guard let f = sakadu_search_find(raw, text, scope, limit, filter.kind, filter.days) else { return SearchResult(query: text, hits: [], total: 0, micros: 0) }
        defer { sakadu_found_free(f) }
        let n = sakadu_found_count(f)
        var hits: [SearchHit] = []
        if n > 0, let base = sakadu_found_hits(f) {
            hits.reserveCapacity(n)
            for i in 0..<n {
                let h = base[i]
                let path = String(cString: h.path)
                let name = String(cString: h.path + Int(h.name_at))
                hits.append(SearchHit(path: path, name: name, isDir: h.is_dir))
            }
        }
        return SearchResult(query: text, hits: hits, total: Int(sakadu_found_total(f)), micros: sakadu_found_micros(f))
    }

    /// 이름에서 검색어와 맞은 곳 (굵게 보일 곳)
    static func marks(query: String, name: String) -> [NSRange] {
        var out = [UInt32](repeating: 0, count: 16)
        let n = out.withUnsafeMutableBufferPointer { sakadu_name_marks(query, name, $0.baseAddress, 8) }
        return (0..<n).map { NSRange(location: Int(out[$0 * 2]), length: Int(out[$0 * 2 + 1])) }
    }
}

/// 폴더 감시 (Rust: sakadu::watch). 탭에 열린 폴더 바로 안에 항목이 생기거나 없어지거나 이름이 바뀌면 알린다.
/// 하위 폴더 안의 일과 파일 내용만 바뀐 것은 오지 않는다. 맞추기·기다리기는 어느 줄에서나
nonisolated final class FolderWatch: @unchecked Sendable {
    private final class Notice {
        let call: @Sendable (String) -> Void
        init(_ call: @escaping @Sendable (String) -> Void) { self.call = call }
    }

    private let raw: OpaquePointer
    private let notice: Notice
    private var watched: [String] = []
    private let lock = NSLock()

    /// onChange(폴더)는 다른 줄에서 불린다. 감시를 시작하지 못하면 nil
    init?(onChange: @escaping @Sendable (String) -> Void) {
        let notice = Notice(onChange)
        let ctx = Unmanaged.passUnretained(notice).toOpaque()
        let changed: SakaduWatchChanged = { ctx, dir in
            guard let ctx, let dir else { return }
            Unmanaged<Notice>.fromOpaque(ctx).takeUnretainedValue().call(String(cString: dir))
        }
        guard let handle = sakadu_watch_start(changed, ctx) else { return nil }
        raw = handle
        self.notice = notice
    }

    // 알림을 끊고 멈춘 뒤에 notice를 놓는다
    deinit { sakadu_watch_free(raw) }

    /// 감시할 폴더를 이것으로 맞춘다 (같으면 그대로)
    func set(_ dirs: [String]) {
        lock.lock()
        defer { lock.unlock() }
        guard dirs != watched else { return }
        watched = dirs
        let copies = dirs.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        var ptrs: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
        ptrs.withUnsafeMutableBufferPointer { sakadu_watch_set(raw, $0.baseAddress, $0.count) }
    }

    /// 폴더의 감시가 걸릴 때까지 기다린다 (길어도 ms). 뒷줄에서, 폴더를 읽기 전에 부른다
    func wait(_ dir: String, ms: UInt64 = 2000) { sakadu_watch_wait(raw, dir, ms) }
}

/// Link 목록은 Rust의 문자열을 복사해 둔다. 디스크 확인과 설정 파일 읽기는 모두 뒷줄에서 한다.
nonisolated struct FolderLink: Equatable, Sendable {
    let name: String
    let path: String
    let id: String
    let members: [String]
    let available: Bool
    /// 물어본 폴더 (members의 것 그대로). 모두를 물었거나 Link 폴더를 물었으면 nil
    let here: String?
    /// 어느 폴더에도 보이지 않는 항목 수 (함께 볼 폴더가 모두 빠졌다). 모두를 물었을 때만 센다
    let unseen: Int

    /// 새 Link 만들기 판의 이름 칸에 처음 들어 있는 이름 (공용 spaces::NEW_NAME). 그대로 두고 만들면 같은 이름의 폴더가 있을 때 뒤에 번호가 붙는다
    static let newName = "새 링크"
    /// 새 Link 폴더를 모아 두는 폴더: 홈 폴더의 LINK (Windows의 C:\\LINK와 같은 규칙으로 01, 02 … 를 만든다). 확인용으로 바꾼다
    nonisolated(unsafe) static var home = NSHomeDirectory() + "/LINK"

    /// 모아 두는 폴더의 번호 폴더(…/LINK/01)인가: 폴더 이름이 번호뿐이라 탭과 경로 줄에는 Link 이름으로 보인다 (공용 Spaces::shown_names와 같다)
    var numbered: Bool {
        let dir = (path as NSString).deletingLastPathComponent, last = (path as NSString).lastPathComponent
        return (dir as NSString).lastPathComponent.uppercased() == "LINK" && last.count >= 2 && last.allSatisfy { $0.isASCII && $0.isNumber }
    }

    /// 아이콘 이름: 폴더 둘이면 사슬, 셋 이상이면 갈래 (공용 link_menu::link_glyph와 같다)
    var icon: String { Self.icon(members.count) }
    static func icon(_ folders: Int) -> String { folders > 2 ? "link-many" : "link" }

    /// member가 묶인 Link들. nil이면 모두
    static func list(member: String?) -> [FolderLink] { take(sakadu_links(member)) }

    /// 다른 서버에 있어 이 Link 폴더를 열어도 저절로 읽지 않는 연결된 폴더 (누르면 읽는다). 서버에 묻지 않는다
    var remoteMembers: Set<String> { Set(members.filter { !sakadu_link_auto_read(path, $0) }) }

    /// folder가 Link 폴더인 Link
    static func of(folder: String) -> FolderLink? { take(sakadu_links_of_folder(folder)).first }

    private static func take(_ links: OpaquePointer?) -> [FolderLink] {
        defer { sakadu_links_free(links) }
        return (0..<sakadu_links_count(links)).compactMap { i in
            guard let row = sakadu_link_at(links, i)?.pointee else { return nil }
            let dirs = (0..<row.count).map { String(cString: row.members[$0]!) }
            return FolderLink(name: String(cString: row.name), path: String(cString: row.path), id: String(cString: row.id),
                              members: dirs, available: row.available, here: dirs.indices.contains(row.here) ? dirs[row.here] : nil, unseen: row.unseen)
        }
    }

    /// 어디에도 안 보이는 항목이 있는 폴더 (하나면 그 범위 폴더, 여럿이면 Link 폴더)
    func unseenFolder() -> String? {
        guard let text = sakadu_link_unseen_folder(id) else { return nil }
        defer { sakadu_string_free(text) }
        return String(cString: text)
    }

    /// 고른 Link 파일들의 '함께 볼 폴더' 메뉴 (#168). 고를 것이 없으면 nil: 한 Link의 파일이 아니거나 묶인 폴더가 둘.
    /// here는 지금 보는 묶인 폴더 (Link 폴더를 직접 열었으면 nil). 폴더에는 묻지 않는다 (Link 기록 파일만 읽는다)
    static func scopeMenu(paths: [String], here: String?) -> ScopeMenu? {
        withPaths(paths) { ptrs, n in
            guard let menu = sakadu_link_scope_menu(ptrs, n, here) else { return nil }
            defer { sakadu_scope_menu_free(menu) }
            func texts(_ p: UnsafePointer<CChar>?) -> [String] { p.map { String(cString: $0).split(separator: "\n").map(String.init) } ?? [] }
            var lines: [ScopeMenu.Line] = []
            while let row = sakadu_scope_menu_line(menu, lines.count)?.pointee {
                lines.append(.init(label: String(cString: row.label), dirs: texts(row.dirs), checked: row.checked, picks: row.kind == 2))
            }
            let at = sakadu_scope_menu_here(menu)
            return ScopeMenu(id: sakadu_scope_menu_text(menu, 0).map { String(cString: $0) } ?? "", members: texts(sakadu_scope_menu_text(menu, 1)),
                             names: texts(sakadu_scope_menu_text(menu, 2)), here: at < 0 ? nil : at, lines: lines)
        }
    }

    /// 끌고 있는 파일을 묶인 폴더 here의 이 Link 구역에 놓으면 할 일
    enum DropWithin: UInt8 { case copy = 0, nothing, widen }

    func dropWithin(paths: [String], here: String) -> DropWithin {
        Self.withPaths(paths) { ptrs, n in DropWithin(rawValue: sakadu_link_drop_within(id, ptrs, n, here)) ?? .copy }
    }

    /// marked면 연결할 폴더로 표시한 폴더와 이어 만든다. 만들면 구성 폴더의 표시가 풀린다
    static func create(name: String, parent: String, members: [String], marked: Bool = false) -> Result<String, CoreError> {
        withPaths(members) { paths, n in
            var error: UnsafeMutablePointer<CChar>?
            defer { sakadu_string_free(error) }
            guard let result = sakadu_link_create(name, parent, paths, n, marked, &error) else {
                return .failure(CoreError(message: error.map { String(cString: $0) } ?? "링크를 만들 수 없어요"))
            }
            defer { sakadu_string_free(result) }
            return .success(String(cString: result))
        }
    }

    /// 모아 두는 폴더(home)에 바로 만든다. 나머지는 create와 같다. 그 폴더를 쓸 수 없어 둘 곳을 골라야 하면 nil
    static func createAtHome(name: String, members: [String], marked: Bool = false) -> Result<String?, CoreError> {
        withPaths(members) { paths, n in
            var error: UnsafeMutablePointer<CChar>?
            defer { sakadu_string_free(error) }
            guard let result = sakadu_link_create_home(name, home, paths, n, marked, &error) else {
                if let error { return .failure(CoreError(message: String(cString: error))) }
                return .success(nil)
            }
            defer { sakadu_string_free(result) }
            return .success(String(cString: result))
        }
    }

    /// 우클릭 'Link' 하위 메뉴의 줄 (Windows와 같은 줄과 말). 고른 경로 그대로 Link 기록과 견주고 폴더에는 묻지 않는다
    static func menuLines(targets: [String], siblings: Bool) -> [LinkMenuLine] {
        withPaths(targets) { paths, n in
            let lines = sakadu_link_lines(paths, n, siblings)
            defer { sakadu_link_lines_free(lines) }
            return (0..<sakadu_link_lines_count(lines)).compactMap { i in
                guard let row = sakadu_link_line_at(lines, i)?.pointee,
                      let kind = LinkMenuLine.Kind(rawValue: row.kind) else { return nil }
                return LinkMenuLine(kind: kind, label: String(cString: row.label), id: row.id.map { String(cString: $0) },
                                    count: row.count, checked: row.checked, enabled: row.enabled)
            }
        }
    }

    /// 연결할 폴더로 표시하거나(on) 푼다. 알림 글. 표시는 앱이 켜져 있는 동안만 남는다
    static func mark(_ targets: [String], on: Bool) -> Result<String, CoreError> {
        withPaths(targets) { paths, n in note { sakadu_link_mark(paths, n, on, &$0) } }
    }

    /// id의 Link에 더한다 (모두 되거나 하나도 안 된다). 알림 글. 더하면 그 폴더의 표시가 풀린다
    static func add(id: String, targets: [String]) -> Result<String, CoreError> {
        withPaths(targets) { paths, n in note { sakadu_link_add(id, paths, n, &$0) } }
    }

    /// 기록의 이름만 바꾼다 (Link 폴더 이름은 그대로). 알림 글
    func rename(_ name: String) -> Result<String, CoreError> {
        Self.note { sakadu_link_rename(id, name, &$0) }
    }

    /// 찾을 수 없게 된 Link 폴더를 옮긴 곳(folder)으로 다시 잇는다. 알림 글
    func relocate(to folder: String) -> Result<String, CoreError> {
        Self.note { sakadu_link_relocate(id, folder, &$0) }
    }

    /// 구성 폴더 하나를 뺀다 (마지막 하나는 빼지 않는다). member는 members의 것 그대로. 알림 글
    func removeMember(_ member: String) -> Result<String, CoreError> {
        Self.note { sakadu_link_remove_member(id, member, &$0) }
    }

    /// 연결할 폴더로 표시한 폴더들 (앱이 켜져 있는 동안만)
    static func marks() -> [String] {
        guard let text = sakadu_link_marks() else { return [] }
        defer { sakadu_string_free(text) }
        return String(cString: text).split(separator: "\n").map(String.init)
    }

    static func clearMarks() { sakadu_link_marks_clear() }

    /// 설정 › 링크의 '폴더' 판에 놓을 폴더들 (공용 link_board::tray_dirs): 보이던 것(kept)은 자리를 지키고 그 뒤로 near, 표시한 폴더는 늘. 폴더에는 묻지 않는다
    static func boardTray(kept: [String], near: [String]) -> [String] {
        withPaths(kept) { kept, k in
            withPaths(near) { near, n in
                guard let text = sakadu_link_board_tray(kept, k, near, n) else { return [] }
                defer { sakadu_string_free(text) }
                return String(cString: text).split(separator: "\n").map(String.init)
            }
        }
    }

    /// 끌고 있는 폴더 dir을 폴더 folder에 놓으면 되는 일
    static func boardDrop(_ dir: String, onFolder folder: String) -> BoardDrop { boardDrop(dir, folder, nil) }
    /// 끌고 있는 폴더 dir을 id의 링크에 놓으면 되는 일
    static func boardDrop(_ dir: String, onLink id: String) -> BoardDrop { boardDrop(dir, nil, id) }

    private static func boardDrop(_ dir: String, _ folder: String?, _ id: String?) -> BoardDrop {
        var text: UnsafeMutablePointer<CChar>?
        let kind = sakadu_link_board_drop(dir, folder, id, &text)
        defer { sakadu_string_free(text) }
        switch kind {
        case 1: return .make
        case 2: return .join
        case 3, 4: return .told(text.map { String(cString: $0) } ?? "", failed: kind == 4)
        default: return .none
        }
    }

    /// 바로 전 Link 기록이 있는지
    static func hasPrevious() -> Bool { sakadu_link_has_prev() }

    /// Link 기록을 바로 전 것으로 (한 번 더 하면 돌아온다). 알림 글
    static func undo() -> Result<String, CoreError> {
        note { sakadu_link_undo(&$0) }
    }

    private static func withPaths<T>(_ list: [String], _ body: ([UnsafePointer<CChar>?], Int) -> T) -> T {
        let copies = list.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        return body(copies.map { UnsafePointer($0) }, copies.count)
    }

    private static func note(_ call: (inout UnsafeMutablePointer<CChar>?) -> UnsafeMutablePointer<CChar>?) -> Result<String, CoreError> {
        var error: UnsafeMutablePointer<CChar>?
        defer { sakadu_string_free(error) }
        guard let result = call(&error) else {
            return .failure(CoreError(message: error.map { String(cString: $0) } ?? "링크를 바꿀 수 없어요"))
        }
        defer { sakadu_string_free(result) }
        return .success(String(cString: result))
    }

    func valid() -> Bool { sakadu_link_valid(id) }

    func remove() -> Result<Void, CoreError> {
        var error: UnsafeMutablePointer<CChar>?
        defer { sakadu_string_free(error) }
        guard sakadu_link_remove(id, &error) else {
            return .failure(CoreError(message: error.map { String(cString: $0) } ?? "링크를 끊을 수 없어요"))
        }
        return .success(())
    }
}

/// 링크 그림판에 폴더를 놓으면 되는 일 (sakadu_link_board_drop): 없음, 새 링크, 그 링크에 더하기, 알리기만 (이미 이어졌거나 이을 수 없다)
nonisolated enum BoardDrop: Sendable, Equatable { case none, make, join, told(String, failed: Bool) }

/// '함께 볼 폴더' 하위 메뉴 (sakadu_link_scope_menu): Link와 묶인 폴더들, 그 폴더를 짧게 부르는 이름, 지금 보는 폴더의 번호, 줄들
nonisolated struct ScopeMenu: Sendable, Equatable {
    struct Line: Sendable, Equatable {
        let label: String
        /// 이 줄을 고르면 함께 볼 묶인 폴더들
        let dirs: [String]
        let checked: Bool
        /// '여럿 고르기…'
        let picks: Bool
    }
    let id: String
    let members: [String]
    let names: [String]
    let here: Int?
    let lines: [Line]
}

/// 'Link' 하위 메뉴의 줄 하나 (sakadu_link_lines). count는 만들기 줄의 구성 폴더 수, id는 더하기 줄의 Link
nonisolated struct LinkMenuLine: Sendable, Equatable {
    enum Kind: UInt8, Sendable { case newFromPicked = 0, mark, unmark, fromMarks, separator, add }
    let kind: Kind
    let label: String
    let id: String?
    let count: Int
    let checked: Bool
    let enabled: Bool
}
