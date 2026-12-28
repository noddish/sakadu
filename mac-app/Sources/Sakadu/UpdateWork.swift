import CryptoKit
import Foundation
import Security

/// 새 버전을 묻고, 받고, 바꿔 넣는 일. 화면은 모른다: 뒷줄에서 부른다 (언제 하고 무엇을 보일지는 Updater, 규칙은 공용 코드 sakadu::update).
/// 받는 파일은 릴리스(release.yml)가 올린 압축 파일이다: 폴더 하나 안에 Sakadu.app
nonisolated enum UpdateWork {
    /// 받을 수 있는 새 버전과 그 압축 파일의 검사값
    struct Offer: Sendable, Equatable {
        let version: UpdateVersion
        let sum: String
    }

    /// 받아서 풀어 둔 새 앱과, 다 쓰고 지울 임시 폴더
    struct Staged: Sendable {
        let app: URL
        let folder: URL
    }

    /// 물은 답
    enum Answer: Sendable, Equatable {
        case found(Offer)
        /// 지금 쓰는 것이 최신이다
        case latest
        /// 묻지 못했거나, 맥용 파일이 없는 릴리스다
        case unknown
    }

    /// 시험: 알림이 뜨면 사람이 누른 것처럼 바로 업데이트한다. "ask"면 '지금 확인'도 스스로 누른다
    static let pressForTest = "SAKADU_UPDATE_PRESS"

    /// 지금 돌고 있는 앱
    static var here: URL { Bundle.main.bundleURL }

    // ── 묻기 ──

    /// 새 버전이 나와 있는지
    static func look() async -> Answer {
        let net = session(nil)
        defer { net.finishTasksAndInvalidate() }
        guard let latest = URL(string: UpdateRule.latestURL) else { return .unknown }
        var ask = URLRequest(url: latest)
        ask.httpMethod = "HEAD"
        guard let (_, reply) = try? await net.data(for: ask), let to = reply.url?.absoluteString else { return .unknown }
        guard let version = UpdateVersion(newerIn: to) else { return UpdateRule.isRelease(to) ? .latest : .unknown }
        guard let sums = URL(string: version.sumURL), let (data, r) = try? await net.data(from: sums),
              (r as? HTTPURLResponse)?.statusCode == 200, let sum = version.sum(in: String(decoding: data, as: UTF8.self)) else { return .unknown }
        return .found(Offer(version: version, sum: sum))
    }

    /// 쿠키와 캐시를 남기지 않는 연결. 앱 이름과 버전만 알린다 (맥이 덧붙이는 '쓰는 언어'도 늘 같은 값으로 가린다)
    private static func session(_ delegate: URLSessionDelegate?) -> URLSession {
        let c = URLSessionConfiguration.ephemeral
        c.httpAdditionalHeaders = ["User-Agent": UpdateRule.userAgent, "Accept-Language": "en"]
        c.httpShouldSetCookies = false
        c.timeoutIntervalForRequest = 30
        c.timeoutIntervalForResource = 30 * 60
        return URLSession(configuration: c, delegate: delegate, delegateQueue: nil)
    }

    // ── 받기 ──

    /// 지금 앱을 바꿀 수 없는 까닭 (받기 전에 본다)
    static var blocked: UpdateTrouble? {
        // 내려받은 자리에서 바로 열면 맥이 앱을 읽기 전용 임시 자리로 옮겨 돌린다: 원래 자리를 알 수 없다
        if here.path.contains("/AppTranslocation/") { return .moved }
        let fm = FileManager.default
        return fm.isWritableFile(atPath: here.path) && fm.isWritableFile(atPath: here.deletingLastPathComponent().path) ? nil : .noWrite
    }

    /// 압축 파일을 받아 검사값과 견주고, 풀어서 이 앱의 새 버전이 맞는지 본다. 지금 앱은 아직 건드리지 않는다.
    /// step: 받은 만큼 (0~100. 다른 줄에서 불린다)
    static func fetch(_ offer: Offer, step: @escaping @Sendable (UInt8) -> Void) async -> Result<Staged, UpdateTrouble> {
        // 지금 앱과 같은 디스크의 임시 폴더 (그래야 한 번에 바꿔 넣는다)
        guard let folder = try? FileManager.default.url(for: .itemReplacementDirectory, in: .userDomainMask, appropriateFor: here, create: true) else {
            return .failure(.noWrite)
        }
        let r = await fetch(offer, into: folder, step: step)
        if case .failure = r { discard(folder) }
        return r.map { Staged(app: $0, folder: folder) }
    }

    private static func fetch(_ offer: Offer, into folder: URL, step: @escaping @Sendable (UInt8) -> Void) async -> Result<URL, UpdateTrouble> {
        guard let from = URL(string: offer.version.zipURL) else { return .failure(.network) }
        let zip = folder.appendingPathComponent("new.zip"), open = folder.appendingPathComponent("new")
        let load = Download(to: zip, step: step)
        let net = session(load)
        defer { net.finishTasksAndInvalidate() }
        if let t = await load.run(net, from) { return .failure(t) }
        guard sha256(zip) == offer.sum, run("/usr/bin/ditto", ["-x", "-k", zip.path, open.path]), let app = app(in: open) else { return .failure(.broken) }
        if let t = wrong(app, offer.version) { return .failure(t) }
        return .success(app)
    }

    static func discard(_ folder: URL) { try? FileManager.default.removeItem(at: folder) }

    /// 파일 하나를 받는다. 알림은 연결이 만든 한 줄에서 차례로 온다
    private final class Download: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
        private let to: URL
        private let step: @Sendable (UInt8) -> Void
        private var last: UInt8 = 0
        private var trouble: UpdateTrouble? = .network
        private var done: CheckedContinuation<UpdateTrouble?, Never>?

        init(to: URL, step: @escaping @Sendable (UInt8) -> Void) { (self.to, self.step) = (to, step) }

        /// 다 받아 to에 두었으면 nil
        func run(_ net: URLSession, _ from: URL) async -> UpdateTrouble? {
            await withCheckedContinuation { c in
                done = c
                net.downloadTask(with: from).resume()
            }
        }

        func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
                        totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
            if max(totalBytesWritten, totalBytesExpectedToWrite) > Int64(UpdateRule.times.max_zip) { return downloadTask.cancel() }
            let p = UpdateRule.percent(totalBytesWritten, of: totalBytesExpectedToWrite)
            if p != last {
                last = p
                step(p)
            }
        }

        func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
            guard (downloadTask.response as? HTTPURLResponse)?.statusCode == 200 else { return }
            do {
                try FileManager.default.moveItem(at: location, to: to)
                trouble = nil
            } catch {
                trouble = .noWrite
            }
        }

        func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
            done?.resume(returning: error == nil ? trouble : .network)
            done = nil
        }
    }

    /// 파일의 SHA-256 (소문자 16진수). 읽지 못하면 nil
    static func sha256(_ file: URL) -> String? {
        guard let f = try? FileHandle(forReadingFrom: file) else { return nil }
        defer { try? f.close() }
        var sum = SHA256()
        do {
            while let part = try f.read(upToCount: 1 << 20), !part.isEmpty { sum.update(data: part) }
        } catch {
            return nil
        }
        return sum.finalize().map { String(format: "%02x", $0) }.joined()
    }

    private static func run(_ tool: String, _ args: [String]) -> Bool {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: tool)
        p.arguments = args
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        guard (try? p.run()) != nil else { return false }
        p.waitUntilExit()
        return p.terminationStatus == 0
    }

    /// 풀어 둔 폴더 안의 앱: 바로 안이나, 감싼 폴더 하나 안 (릴리스는 감싼 폴더로 올린다)
    private static func app(in folder: URL) -> URL? {
        let fm = FileManager.default
        let inside = (try? fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        return ([folder] + inside).map { $0.appendingPathComponent("Sakadu.app", isDirectory: true) }.first { fm.fileExists(atPath: $0.path) }
    }

    /// 받은 앱을 넣으면 안 되는 까닭: 다른 앱이거나 다른 버전, 망가진 서명, 이 맥에서 열 수 없는 앱
    private static func wrong(_ app: URL, _ version: UpdateVersion) -> UpdateTrouble? {
        guard let data = try? Data(contentsOf: app.appendingPathComponent("Contents/Info.plist")),
              let info = (try? PropertyListSerialization.propertyList(from: data, format: nil)) as? [String: Any],
              info["CFBundleIdentifier"] as? String == Bundle.main.bundleIdentifier,
              info["CFBundleShortVersionString"] as? String == version.text, isSealed(app) else { return .broken }
        return runs(on: info["LSMinimumSystemVersion"] as? String ?? "") ? nil : .oldSystem
    }

    /// 서명이 앱의 모든 파일과 맞는지 (애드혹 서명이라 누가 만들었는지는 알 수 없다: 그것은 GitHub의 검사값으로 믿는다)
    private static func isSealed(_ app: URL) -> Bool {
        var code: SecStaticCode?
        guard SecStaticCodeCreateWithPath(app as CFURL, [], &code) == errSecSuccess, let code else { return false }
        return SecStaticCodeCheckValidity(code, SecCSFlags(rawValue: UInt32(kSecCSCheckAllArchitectures)), nil) == errSecSuccess
    }

    /// 이 맥의 macOS가 앱이 바라는 판("14.0")보다 낮지 않은지. 적혀 있지 않으면 된다
    static func runs(on minimum: String) -> Bool {
        let n = minimum.split(separator: ".").map { Int($0) ?? 0 } + [0, 0, 0]
        return ProcessInfo.processInfo.isOperatingSystemAtLeast(OperatingSystemVersion(majorVersion: n[0], minorVersion: n[1], patchVersion: n[2]))
    }

    // ── 바꿔 넣기 ──

    /// 지금 앱의 자리에 새 앱을 넣는다 (한 번에 맞바꾸고 예전 앱은 지운다). 도는 중인 앱은 꺼질 때까지 그대로 돈다
    static func swap(_ staged: Staged) -> UpdateTrouble? {
        defer { discard(staged.folder) }
        do {
            _ = try FileManager.default.replaceItemAt(here, withItemAt: staged.app, options: .usingNewMetadataOnly)
            return nil
        } catch {
            return .noWrite
        }
    }

    /// 이 앱이 꺼지기를 (길어도 1분) 기다렸다가 같은 자리의 새 앱을 여는 일을 맡긴다. 부른 뒤에 앱을 끈다.
    /// 막 꺼진 앱을 맥이 아직 도는 것으로 여기면 열기가 실패할 수 있어 몇 번 다시 한다
    static func openAfterQuit() -> Bool {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/bin/sh")
        p.arguments = ["-c", """
            n=0
            while /bin/kill -0 "$1" 2>/dev/null && [ $n -lt 300 ]; do n=$((n + 1)); /bin/sleep 0.2; done
            for again in 1 2 3 4 5; do /usr/bin/open "$2" && exit 0; /bin/sleep 1; done
            """, "sh", String(ProcessInfo.processInfo.processIdentifier), here.path]
        // open은 받은 환경 변수를 새 앱에 넘긴다: 시험에서 새 앱이 또 업데이트하지 않게 뺀다 (Windows와 같다)
        p.environment = ProcessInfo.processInfo.environment.filter { $0.key != pressForTest }
        return (try? p.run()) != nil
    }
}
