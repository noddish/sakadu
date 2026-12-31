import AppKit
import UniformTypeIdentifiers

/// 표시용 형식. 크기는 Finder처럼 1000 단위 (tokens.js `mac`: 같은 파일이 두 앱에서 다른 크기로 보이지 않게)
enum Fmt {
    static func bytes(_ b: UInt64) -> String {
        if b < 1000 { return "\(b) B" }
        let units = ["KB", "MB", "GB", "TB"]
        var v = Double(b) / 1000
        var i = 0
        while v >= 1000 && i < units.count - 1 {
            v /= 1000
            i += 1
        }
        if v < 10 {
            let s = String(format: "%.1f", v)
            return "\(s.hasSuffix(".0") ? String(s.dropLast(2)) : s) \(units[i])"
        }
        return "\(Int(v.rounded())) \(units[i])"
    }

    private static let clock: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "ko_KR")
        f.dateStyle = .none
        f.timeStyle = .short
        return f
    }()

    /// 날짜 꼴: 오늘·어제는 시각까지 "오늘 오후 2:32" (같은 날 고친 파일을 가릴 수 있게), 올해는 "11월 2일", 그 전은 "2025. 3. 4."
    /// 날짜를 늘 "2026-11-03 09:12" 꼴로 보인다 (설정의 날짜 꼴. 끄면 "오늘·어제" 꼴)
    static var fullDates = false
    private static let full: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd HH:mm"
        return f
    }()

    static func date(_ d: Date?, now: Date = Date()) -> String {
        guard let d else { return "" }
        if fullDates { return full.string(from: d) }
        let cal = Calendar.current
        if cal.isDate(d, inSameDayAs: now) { return "오늘 " + clock.string(from: d) }
        if let y = cal.date(byAdding: .day, value: -1, to: now), cal.isDate(d, inSameDayAs: y) { return "어제 " + clock.string(from: d) }
        let c = cal.dateComponents([.year, .month, .day], from: d)
        if c.year == cal.component(.year, from: now) { return "\(c.month!)월 \(c.day!)일" }
        return "\(c.year!). \(c.month!). \(c.day!)."
    }

    /// 칸 아래 경로 막대의 개수·선택 글
    /// 좁은 자리의 날짜 꼴 (찾기 결과 줄): 오늘은 시각만 "오후 2:32", 어제는 "어제", 나머지는 date와 같다
    static func shortDate(_ d: Date?, now: Date = Date()) -> String {
        guard let d else { return "" }
        // 좁은 자리라 날짜만 (시각은 이름표에 있다)
        if fullDates { return String(full.string(from: d).prefix(10)) }
        let cal = Calendar.current
        if cal.isDate(d, inSameDayAs: now) { return clock.string(from: d) }
        if let y = cal.date(byAdding: .day, value: -1, to: now), cal.isDate(d, inSameDayAs: y) { return "어제" }
        return date(d, now: now)
    }

    static func status(total: Int, selected: Int, selectedBytes: UInt64) -> String {
        if selected == 0 { return "\(total)개" }
        return "\(total)개 중 \(selected)개 선택" + (selectedBytes > 0 ? " · \(bytes(selectedBytes))" : "")
    }

    private static var placeCache: [String: String] = [:]
    /// Link의 번호 폴더(…/LINK/01)에 보일 이름: 경로 → Link 이름 (Windows의 pane::set_link_names). 창이 Link 목록을 읽을 때마다 맞춘다
    static var linkNames: [String: String] = [:] { didSet { if linkNames != oldValue { placeCache = [:] } } }

    /// 경로를 맨 위 폴더부터 나눈다 (경로 막대와 같은 마디): 홈 아래는 홈부터, 바깥 디스크는 그 디스크부터, 나머지는 시동 디스크부터
    static func crumbPaths(_ path: String) -> [String] {
        let home = NSHomeDirectory()
        var base = "/"
        if path == home || path.hasPrefix(home + "/") {
            base = home
        } else if path.hasPrefix("/Volumes/"), let vol = path.split(separator: "/").dropFirst().first {
            base = "/Volumes/" + vol
        }
        var paths = [base]
        var cur = base
        let rest = path == base ? "" : String(path.dropFirst(base == "/" ? 1 : base.count + 1))
        for part in rest.split(separator: "/") {
            cur = (cur as NSString).appendingPathComponent(String(part))
            paths.append(cur)
        }
        return paths
    }

    /// 폴더 경로를 보일 꼴 (시안 pathText): "홈 › 문서 › 업무", 바깥은 "Macintosh HD › 응용 프로그램". 폴더마다 한 번 묻고 기억한다
    static func displayPath(_ path: String) -> String {
        if let s = placeCache[path] { return s }
        let s = crumbPaths(path).map(displayName).joined(separator: " › ")
        placeCache[path] = s
        return s
    }

    /// Finder에 보이는 이름 (데스크탑, 응용 프로그램 같은 현지화 이름). 홈은 계정 이름 대신 "홈" (시안).
    /// 디스크에 묻는다: 경로 막대·탭처럼 몇 개만 쓴다
    static func displayName(_ path: String) -> String {
        if path == NSHomeDirectory() { return "홈" }
        if let name = linkNames[path] { return name }
        return FileManager.default.displayName(atPath: path)
    }
}

/// 종류 이름과 아이콘. 확장자로만 정해 디스크에 묻지 않는다 (네트워크 폴더에서도 멈추지 않게).
/// 앱(.app)처럼 그 파일만의 아이콘이 있는 것은 그 파일에 묻는다.
enum Kinds {
    private static var kindCache: [String: String] = [:]
    private static var iconCache: [String: NSImage] = [:]

    nonisolated static func isPackageExt(_ ext: String) -> Bool {
        // 폴더의 확장자로 물어야 한다 (기본값은 '파일'로 보고 묻는다)
        guard !ext.isEmpty, let t = UTType(filenameExtension: ext, conformingTo: .directory) else { return false }
        return t.conforms(to: .package)
    }

    static func kind(_ item: FileItem) -> String {
        if item.isFolder { return "폴더" }
        let key = (item.isDir ? "/" : "") + item.ext
        if let k = kindCache[key] { return k }
        let type = UTType(filenameExtension: item.ext, conformingTo: item.isDir ? .directory : .data)
        let k = type?.localizedDescription ?? (item.ext.isEmpty ? "문서" : "\(item.ext.uppercased()) 파일")
        kindCache[key] = k
        return k
    }

    static func icon(_ item: FileItem) -> NSImage {
        if item.isPackage { return fileIcon(item.path) }
        let key = item.isFolder ? "/folder" : item.ext
        if let i = iconCache[key] { return i }
        let type: UTType = item.isFolder ? .folder : (UTType(filenameExtension: item.ext) ?? .data)
        let i = NSWorkspace.shared.icon(for: type)
        iconCache[key] = i
        return i
    }

    /// 그 파일 자체의 아이콘 (특별한 폴더, 앱, 디스크)
    static func fileIcon(_ path: String) -> NSImage {
        let key = "path:" + path
        if let i = iconCache[key] { return i }
        let i = NSWorkspace.shared.icon(forFile: path)
        iconCache[key] = i
        return i
    }
}
