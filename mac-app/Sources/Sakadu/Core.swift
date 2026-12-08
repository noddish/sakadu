import Foundation
import SakaduBridge

/// Rust 공용 코드(sakadu)를 부르는 곳. C 연결부(sakadu_bridge.h)는 여기서만 쓴다.

/// 정렬 열 (pane::SortKey와 같은 번호)
nonisolated enum SortKey: UInt8 {
    case name = 0, modified = 1, kind = 2, size = 3
}

nonisolated struct SortOrder: Equatable, Sendable {
    var key: SortKey = .name
    var desc = false
}

/// 폴더 항목 하나 (보일 때 그 자리에서 만든다)
nonisolated struct FileItem {
    let name: String
    let path: String
    let size: UInt64
    let modified: Date?
    let isDir: Bool
    let isHidden: Bool
    /// 파일 번호 (inode). 파일 작업이 실행 직전에 그 항목인지 다시 본다. 모르면 0
    let fileID: UInt64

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
    private(set) var count: Int

    private init(raw: OpaquePointer, path: String, archive: String?) {
        self.raw = raw
        self.path = path
        self.archive = archive
        count = sakadu_listing_count(raw)
        base = sakadu_listing_entries(raw)
    }

    deinit { sakadu_listing_free(raw) }

    /// 폴더를 읽는다 (압축 파일 자체나 그 안이면 압축 파일 안). 네트워크 폴더면 오래 걸릴 수 있어 메인 줄이 아닌 곳에서 부른다
    static func load(path: String, showHidden: Bool, sort: SortOrder) -> Result<Listing, CoreError> {
        var err: UnsafeMutablePointer<CChar>?
        guard let raw = sakadu_list_dir(path, showHidden, sort.key.rawValue, sort.desc, &err) else {
            let msg = err.map { String(cString: $0) } ?? "폴더를 읽지 못했어요"
            sakadu_string_free(err)
            return .failure(CoreError(message: msg))
        }
        return .success(Listing(raw: raw, path: path, archive: Archive.of(path)))
    }

    func resort(_ sort: SortOrder) {
        sakadu_listing_sort(raw, sort.key.rawValue, sort.desc)
        base = sakadu_listing_entries(raw)
        count = sakadu_listing_count(raw)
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
            path: (path as NSString).appendingPathComponent(name),
            size: e.size,
            modified: e.modified == 0 ? nil : Date(timeIntervalSince1970: TimeInterval(e.modified)),
            isDir: dir,
            isHidden: e.flags & SAKADU_ENTRY_HIDDEN != 0,
            fileID: e.file_id
        )
    }

    /// 이름으로 줄 번호 찾기 (선택 되살리기)
    func index(of name: String) -> Int? {
        (0..<count).first { self.name(at: $0) == name }
    }
}

/// 압축 파일 (Rust: sakadu::archive_mac). 안은 폴더처럼 읽고, 파일을 열거나 복사하려면 임시 폴더에 꺼낸다
nonisolated enum Archive {
    /// 압축 파일 안의 알림 (공용 코드의 말)
    static var readOnly: String { String(cString: sakadu_archive_note(0)) }
    static var extracting: String { String(cString: sakadu_archive_note(1)) }
    static var noLook: String { String(cString: sakadu_archive_note(2)) }

    /// 경로가 압축 파일 자체나 그 안이면 그 압축 파일
    static func of(_ path: String) -> String? {
        guard let s = sakadu_archive_of(path) else { return nil }
        defer { sakadu_string_free(s) }
        return String(cString: s)
    }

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
    /// 지금 칸에 열려 있던 탭 경로와 지금 탭 번호
    var tabs: [String]
    var activeTab: Int
}

enum Core {
    static var version: String { String(cString: sakadu_core_version()) }

    /// 즐겨찾기 (어느 공간에서나 보이는 것)
    static func favorites() -> [SideItem] {
        guard let r = sakadu_favorites_load() else { return [] }
        defer { sakadu_rows_free(r) }
        return rows(r)
    }

    /// 작업 공간 목록과 지금 공간 번호 (~/Library/Application Support/Sakadu/workspaces.txt). 읽기만 한다
    static func workspaces() -> (list: [WorkspaceInfo], current: Int) {
        guard let w = sakadu_workspaces_load() else { return ([], 0) }
        defer { sakadu_workspaces_free(w) }
        let n = sakadu_workspaces_count(w)
        var list: [WorkspaceInfo] = []
        for i in 0..<n {
            let name = sakadu_workspace_name(w, i).map { String(cString: $0) } ?? ""
            let color = sakadu_workspace_color(w, i).map { String(cString: $0) } ?? ""
            var pins: [SideItem] = []
            if let r = sakadu_workspace_pins(w, i) {
                pins = rows(r)
                sakadu_rows_free(r)
            }
            var active = 0
            var tabs: [String] = []
            if let r = sakadu_workspace_tabs(w, i, &active) {
                tabs = rows(r).map(\.path)
                sakadu_rows_free(r)
            }
            list.append(WorkspaceInfo(name: name, color: color, pins: pins, tabs: tabs, activeTab: active))
        }
        let current = Int(sakadu_workspaces_current(w))
        return (list, max(0, current))
    }

    private static func rows(_ r: OpaquePointer) -> [SideItem] {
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
    init(roots: [String] = [], onChange: @escaping @Sendable () -> Void) {
        let notice = Notice(onChange)
        self.notice = notice
        let ctx = Unmanaged.passUnretained(notice).toOpaque()
        let changed: SakaduSearchChanged = { ctx in
            guard let ctx else { return }
            Unmanaged<Notice>.fromOpaque(ctx).takeUnretainedValue().call()
        }
        let copies = roots.map { strdup($0) }
        defer { copies.forEach { free($0) } }
        var ptrs: [UnsafePointer<CChar>?] = copies.map { UnsafePointer($0) }
        let handle: OpaquePointer = ptrs.withUnsafeMutableBufferPointer { sakadu_search_start($0.baseAddress, $0.count, changed, ctx) }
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

    var status: SearchStatus {
        let s = sakadu_search_status(raw)
        return SearchStatus(ready: s.ready, entries: Int(s.entries), denied: Int(s.denied))
    }

    /// 할 일이 없어질 때까지 기다린다 (시험·창 그림)
    @discardableResult
    func settle(ms: UInt64) -> Bool { sakadu_search_settle(raw, ms) }

    /// 이름으로 찾는다 (검색어 규칙은 Windows판과 같다). 위에서부터 limit개
    func find(_ text: String, scope: String? = nil, limit: Int = 200) -> SearchResult {
        guard let f = sakadu_search_find(raw, text, scope, limit) else { return SearchResult(query: text, hits: [], total: 0, micros: 0) }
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
