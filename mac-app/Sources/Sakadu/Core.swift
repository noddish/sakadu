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
    private let raw: OpaquePointer
    private var base: UnsafePointer<SakaduEntry>?
    private(set) var count: Int

    private init(raw: OpaquePointer, path: String) {
        self.raw = raw
        self.path = path
        count = sakadu_listing_count(raw)
        base = sakadu_listing_entries(raw)
    }

    deinit { sakadu_listing_free(raw) }

    /// 폴더를 읽는다. 네트워크 폴더면 오래 걸릴 수 있어 메인 줄이 아닌 곳에서 부른다
    static func load(path: String, showHidden: Bool, sort: SortOrder) -> Result<Listing, CoreError> {
        var err: UnsafeMutablePointer<CChar>?
        guard let raw = sakadu_list_dir(path, showHidden, sort.key.rawValue, sort.desc, &err) else {
            let msg = err.map { String(cString: $0) } ?? "폴더를 읽지 못했어요"
            sakadu_string_free(err)
            return .failure(CoreError(message: msg))
        }
        return .success(Listing(raw: raw, path: path))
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
            isHidden: e.flags & SAKADU_ENTRY_HIDDEN != 0
        )
    }

    /// 이름으로 줄 번호 찾기 (선택 되살리기)
    func index(of name: String) -> Int? {
        (0..<count).first { self.name(at: $0) == name }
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
